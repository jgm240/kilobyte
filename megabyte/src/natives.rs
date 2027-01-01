//! The desktop's own programs, drawn with pixels: Files, the picture viewer,
//! Pixel Paint, the system monitor, Looks and About.
use crate::gfx::{corner, fit, mix, text_width, wrap, Canvas, Color, Rect};
use crate::apps;
use crate::easy;
use crate::form::Form;
use crate::games;
use crate::icons;
use crate::keys::{Key, Sym, CTRL};
use crate::office;
use crate::look::{home, kilobyte_setting, wallpaper, Look, Settings, ACCENTS, LOOKS, WALLPAPERS};
use crate::more;
use crate::play;
use crate::png;
use crate::sys;
use crate::talk;
use crate::three::{Saver, SAVERS};
use crate::web;
use crate::xapp::XApp;
use std::os::fd::RawFd;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// What one of these programs wants from the desktop.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Open a file or folder with the program for it (true: ask which one).
    Open(PathBuf, bool),
    /// Start a program of the Programs menu.
    Start(String),
    /// Open this with one of the desktop's own programs.
    With(&'static str, PathBuf),
    /// A command in a terminal window: which program it is, the title.
    Run(String, String, Vec<String>),
    /// A graphical program in a window: which of the desktop's it belongs to, its
    /// name, its command.
    Window(String, String, Vec<String>),
    Note(String, String),
    /// A note, but only when its window is not in front.
    Tell(String, String),
    /// Into the trash with these.
    Discard(Vec<PathBuf>),
    /// Programs were installed or removed: look again.
    Programs,
    /// Show this screen saver.
    Saver(String),
    /// Change a setting of the desktop.
    Set(&'static str, String),
    /// A menu at the pointer: what it says and what `menu` is then told.
    Menu(Vec<(String, String)>),
    Clip(String),
    /// What was copied last, please.
    Paste,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
    Move,
    Down(u8),
    Double,
    Up(u8),
    Wheel(i32),
}

pub trait Native {
    fn title(&self) -> String;
    /// The size its inside would like.
    fn size(&self) -> (i32, i32);
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look);
    /// These say whether it has to be drawn again.
    fn key(&mut self, k: &Key) -> bool;
    /// A key was let go; None: all of them, somebody else has the keyboard now.
    fn released(&mut self, _: Sym) {}
    /// `x`, `y` from its top left corner; `r` is its size.
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool;
    fn tick(&mut self) -> bool {
        false
    }
    fn menu(&mut self, _action: &str) {}
    fn asks(&mut self) -> Vec<Ask> {
        vec![]
    }
    /// The answer for the program it is there for (once).
    fn answer(&mut self) -> Option<(i32, String)> {
        None
    }
    fn form(self: Box<Self>) -> Option<Form> {
        None
    }
    fn as_form(&mut self) -> Option<&mut Form> {
        None
    }
    fn paste(&mut self, _: &str) -> bool {
        false
    }
    fn copy(&self) -> Option<String> {
        None
    }
    /// May it be closed? If not, it asks what to do about it itself.
    fn closing(&mut self) -> bool {
        true
    }
    /// A program of this group wants another connection to an X server (gate.rs);
    /// given back if that is not here.
    fn caller(&mut self, _group: i32, s: std::os::unix::net::UnixStream) -> Option<std::os::unix::net::UnixStream> {
        Some(s)
    }
    /// It moves: draw it as often as possible.
    fn lively(&self) -> bool {
        false
    }
    /// Something it waits for: the desktop looks after it at once.
    fn fd(&self) -> Option<RawFd> {
        None
    }
    /// Show this too, in the same window.
    fn open(&mut self, _: &Path) -> bool {
        false
    }
    /// What it shows, as text (for the tests).
    fn dump(&self) -> String {
        String::new()
    }
    /// The process it shows, if it is one of another program.
    fn process(&self) -> Option<u32> {
        None
    }
    /// Its own picture, `n` pixels a side (programs of others bring one).
    fn icon(&self, _n: i32) -> Option<std::rc::Rc<crate::vector::Img>> {
        None
    }
    /// The window of an X program (guest.rs).
    fn guest(&mut self) -> Option<&mut crate::guest::Guest> {
        None
    }
    /// It has a title bar and buttons of its own: no frame but a thin line.
    fn bare(&self) -> bool {
        false
    }
    /// Its number on the X server, or 0.
    fn x_id(&self) -> u32 {
        0
    }
    /// Something that plays: does it just now? None: it has nothing to play.
    fn plays(&self) -> Option<bool> {
        None
    }
    /// The keys for music: before, play or pause, next.
    fn media(&mut self, _: crate::keys::Extra) {}
    /// This folder goes away (a stick that is taken out): do not stay in it.
    fn leave(&mut self, _: &Path) {}
    /// The folder or file it shows, to find it again.
    fn shows(&self) -> Option<PathBuf> {
        None
    }
}

/// The programs here, as lines of Kilobyte's table: ID|category|name|help|sign|size.
pub const TABLE: &str = "\
mb:files|main|Files|Your folders and files, with icons|Fi|M
mb:install|system|Install Megabyte|Copy this system to the computer's disk|↓↓|M
mb:terminal|system|Terminal|Tell the computer what to do in words|>_|M
mb:paint|accessories|Pixel Paint|Draw pixel pictures and save them as PNG|Px|M
mb:view|media|Picture Viewer|Look at the pictures in your Pictures folder|Pi|M
mb:edit|main|Editor|Write and change text|Ed|L
mb:calc|accessories|Calculator|Sums with buttons, or type them|+-|S
mb:clock|accessories|Clock|The time, a stopwatch and a timer|Cl|S
mb:calendar|accessories|Calendar|Months, appointments and what is to do|31|M
mb:chars|accessories|Character Map|Letters and signs to copy|Ch|M
mb:sound|media|Sound|How loud everything is|So|M
mb:music|media|Music|Your songs, with dancing bars|Mu|M
mb:mines|games|Mines|Games of old: find the mines|* |M
mb:solitaire|games|Solitaire|Klondike patience with real cards|♠♥|M
mb:reversi|games|Reversi|Turn the stones over|○◙|M
mb:chess|games|Chess|Chess against the computer|Kq|M
mb:sudoku|games|Sudoku|Every row, column and box has 1 to 9|#9|M
mb:snake|games|Snake|Eat and grow|~~|M
mb:robots|games|Robots|Let the robots run into each other|R |M
mb:hangman|games|Hangman|Guess the word|_a|M
mb:buggy|games|Moon Buggy|Drive across the moon|o=|M
mb:rain|games|Rain|Rain to look at|' |M
mb:worms|games|Worms|Worms to look at|~ |M
mb:sheet|main|Spreadsheet|Tables that calculate; also XLSX and ODS|##|M
mb:find|system|Find|Programs, settings, files and what is in them|?f|M
mb:fans|accessories|Fan Control|Temperatures and how fast the fans turn|F |M
mb:typing|accessories|Typing Tutor|Learn to type with ten fingers|Ty|M
mb:browser|main|Browser|The whole web, with video and web apps (Chromium)|@@|L
mb:web|main|Web|Web pages with pictures and links, light and quick|@ |M
mb:mail|main|Email|Read and write email|M@|M
mb:rooms|internet|Chat|Talk in chat rooms (IRC)|☺☺|M
mb:messenger|internet|Messenger|Talk to Kilobyte computers on this network, and send files|☺»|M
mb:monitor|system|System Monitor|Processor, memory, network and the busiest programs|Mo|M
mb:looks|system|Looks|Colours, wallpaper and the size of the pixels|Lk|M
mb:about|system|About Megabyte|What this is|Mb|S
mb:welcome|system|Welcome|A first look around, and how things should look|We|M
mb:help|system|Help|How do I…? Answers, with a button that opens the right thing|? |M
mb:settings|system|Settings|Wi-Fi, colours, sound, printers, users and more|Se|M
mb:shop|main|Get Programs|Office, photos, learning, games: free programs to get|GP|M
mb:sticky|accessories|Sticky Notes|Notes that stay on your desktop|St|S
mb:trash|system|Trash|What you threw away, to put back|Tr|M
mb:todo|main|To Do|Lists of what you want to do or buy|TD|M
mb:journal|main|Journal|A page for every day, and how it was|Jo|M
mb:weather|main|Weather|Now and the next days|We|M
mb:news|main|News|What happened, from the sites you like: whole articles|Ne|L
mb:podcasts|media|Podcasts|Find podcasts, follow them and listen|Po|L
mb:cast|internet|Wireless Screen|This screen on a television, or a telephone's here (Miracast)|Ws|M
mb:remote|internet|Remote Computer|Windows or another computer in a window (remote desktop, SSH)|Rm|M
mb:convert|accessories|Converter|Metres to feet, cups to litres, Celsius to Fahrenheit|Cv|M
mb:world|accessories|World Clock|What time is it for the people you know?|WC|M
mb:cards|accessories|Flashcards|Learn words, or anything with question and answer|FC|M
mb:haptics|accessories|Haptics|Taps and buzzes on a Mac's trackpad: feel them, make your own|Hp|M
mb:piano|media|Piano|Play with the mouse or the keyboard; it teaches four songs|Pi|M
mb:recorder|media|Recorder|Record your voice|Re|M
mb:breathe|accessories|Breathe|A quiet minute|Br|S
mb:calm|media|Calm|Rain, the sea or a fire, to work, read or fall asleep by|Ca|M
mb:rewind|main|Rewind|Your files as they were an hour, a day or a month ago|«R|L
mb:phone|main|From My Phone|Photos and files from your phone, and to it|Ph|M
mb:visit|internet|Visit Somebody|Your pet goes to another Megabyte computer, with a few words from you|Vi|M
mb:maker|games|Build a Game|Draw somebody, put blocks where they belong, press Play|BG|L
mb:puzzle|games|Picture Puzzle|Slide the pieces until the picture is whole|PP|M
mb:merge|games|Merge|Push numbers together until they are huge|2^|M
mb:bricks|games|Bricks|A ball, a bat and a wall|==|M
mb:pairs|games|Pairs|Turn two cards over: are they the same?|PP|M
mb:four|games|Four in a Row|Four of your colour in a row win|4 |M
";

/// Kilobyte's text-mode programs that have one of these instead.
pub const INSTEAD: &[(&str, &str)] = &[
    ("Files", "mb:files"),
    ("Terminal", "mb:terminal"),
    ("Install", "mb:install"),
    ("Paint", "mb:paint"),
    ("Pictures", "mb:view"),
    ("Editor", "mb:edit"),
    ("Calculator", "mb:calc"),
    ("Clock", "mb:clock"),
    ("Agenda", "mb:calendar"),
    ("Month", "mb:calendar"),
    ("Charmap", "mb:chars"),
    ("Sound", "mb:sound"),
    ("Music", "mb:music"),
    ("Mines", "mb:mines"),
    ("Solitaire", "mb:solitaire"),
    ("Reversi", "mb:reversi"),
    ("Chess", "mb:chess"),
    ("Sudoku", "mb:sudoku"),
    ("Snake", "mb:snake"),
    ("Robots", "mb:robots"),
    ("Hangman", "mb:hangman"),
    ("MoonBuggy", "mb:buggy"),
    ("Rain", "mb:rain"),
    ("Worms", "mb:worms"),
    ("Spreadsheet", "mb:sheet"),
    ("Find", "mb:find"),
    ("Fans", "mb:fans"),
    ("Typing", "mb:typing"),
    ("Web", "mb:web"),
    ("Mail", "mb:mail"),
    ("Chat", "mb:rooms"),
    ("Messenger", "mb:messenger"),
    ("Help", "mb:help"),
    ("Settings", "mb:settings"),
    ("Store", "mb:shop"),
    ("Trash", "mb:trash"),
    ("Feeds", "mb:news"),
    ("Podcasts", "mb:podcasts"),
    ("Remote", "mb:remote"),
];

/// Kilobyte's programs that make no sense on a desktop of pixels.
pub const NOT_HERE: &[&str] = &["ASCIIArt", "Rain", "Worms", "mb:rain", "mb:worms", "Adventure", "Month"];

/// Names and words for those that stay: what they are for, not how they look in text mode.
pub const NAMES: &[(&str, &str, &str)] = &[
    ("Terminal", "Terminal", "Tell the computer what to do in words"),
    ("BBS", "Bulletin Boards", "Call bulletin board systems that still run today"),
    ("BBSHost", "Host a Board", "Let friends dial into this computer"),
    ("YouTube", "Online Videos", "Search video sites; watch or save"),
    ("TimeMachine", "Internet Time Machine", "Web pages as they were, years ago"),
    ("Network", "Network Folders", "Shared folders of other computers"),
    ("Share", "Shared Folders", "Let other computers use folders of this one"),
    ("Citrix", "Company Desktop", "The desktop of a company or school"),
    ("Video", "Video Player", "Films and videos"),
    ("Camera", "Camera", "Look, take photos, scan QR codes"),
    ("Disc", "Disc Player", "DVD films, audio CDs and data discs"),
    ("Today", "Today", "Date, weather, appointments and news"),
    ("Notes", "Notes", "Quick notes with search and #tags"),
    ("Dictionary", "Dictionary", "Look up words, translate sentences"),
    ("Encyclopedia", "Encyclopedia", "An encyclopedia to read offline"),
    ("Cardfile", "Cardfile", "Names, addresses and notes on cards"),
    ("Battery", "Battery", "Charge, time left and health"),
    ("Print", "Print", "Send a file to the printer"),
    ("USB", "USB Sticks", "Open, remove safely or format a stick"),
    ("Backup", "Backup", "Keep a copy of your files, bring them back"),
    ("Sync", "Sync", "The same documents on all your computers"),
    ("DOS", "DOS Programs", "Programs and games for DOS"),
    ("Wine", "Windows Programs", "Run programs made for Windows"),
    ("Saver", "Screen Saver", "Start it now"),
    ("Lock", "Lock the Screen", "Hide everything until your password is typed"),
    ("Stories", "Text Adventures", "Stories you play by typing"),
    ("OpenX", "Open a Program", "Start any installed program by its command"),
    ("Users", "Switch User", "Let somebody else log in; yours keeps running"),
    ("Shutdown", "Shut Down", "Turn the computer off"),
    ("Restart", "Restart", "Start the computer again"),
    ("Install", "Install Megabyte", "Copy this system to the computer's disk"),
];

pub fn instead(id: &str) -> Option<&'static str> {
    INSTEAD.iter().find(|(k, _)| *k == id).map(|(_, n)| *n)
}

/// Whether it can open this file.
pub fn takes(id: &str, path: Option<&Path>) -> bool {
    match (id, path) {
        // (without an account the setup comes first)
        ("mb:mail", _) => talk::has_account(),
        (_, None) => true,
        ("mb:edit", Some(p)) => !matches!(p.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref(), Some("docx" | "odt" | "doc" | "rtf")),
        ("mb:files" | "mb:view" | "mb:music" | "mb:paint" | "mb:sheet" | "mb:web" | "mb:browser" | "mb:x", _) => true,
        _ => false,
    }
}

pub fn make(id: &str, path: Option<&Path>, settings: &Settings) -> Option<Box<dyn Native>> {
    Some(match id {
        "mb:files" => Box::new(Files::new(path.map_or_else(home, Path::to_path_buf))),
        "mb:view" => Box::new(View::new(path)),
        "mb:paint" => Box::new(Paint::new()),
        "mb:monitor" => Box::new(Monitor::new()),
        "mb:looks" => {
            let mut l = Looks::new(settings);
            if let Some(p) = path {
                l.open(p);
            }
            Box::new(l)
        }
        "mb:welcome" => Box::new(easy::Welcome::new(settings)),
        "mb:help" => Box::new(easy::Help::new(path)),
        "mb:settings" => Box::new(easy::Prefs::new()),
        "mb:shop" => Box::new(easy::Shop::new()),
        "mb:sticky" => Box::new(easy::Sticky::new(path)),
        "mb:trash" => Box::new(more::Trash::new()),
        "mb:todo" => Box::new(more::Todo::new()),
        "mb:journal" => Box::new(more::Journal::new()),
        "mb:weather" => Box::new(crate::forecast::Forecast::new()),
        "mb:cast" => Box::new(crate::cast::Cast::new()),
        "mb:remote" => Box::new(crate::remote::Remote::new(path)),
        "mb:news" => Box::new(crate::news::News::new()),
        "mb:podcasts" => Box::new(crate::podcasts::Podcasts::new()),
        "mb:convert" => Box::new(more::Convert::new()),
        "mb:world" => Box::new(more::World::new()),
        "mb:cards" => Box::new(more::Cards::new()),
        "mb:piano" => Box::new(more::Piano::new()),
        "mb:haptics" => Box::new(crate::buzz::Haptics::new(settings)),
        "mb:install" => Box::new(crate::setup::Setup::new()),
        "mb:recorder" => Box::new(more::Recorder::new()),
        "mb:breathe" => Box::new(more::Breathe::new()),
        "mb:calm" => Box::new(crate::calm::Calm::new()),
        "mb:rewind" => Box::new(crate::rewind::Rewind::new(path)),
        "mb:phone" => Box::new(crate::phone::Phone::new(path)),
        "mb:maker" => Box::new(crate::maker::Maker::new(path)),
        "mb:visit" => Box::new(crate::visit::Visit::new(settings)),
        "mb:puzzle" => Box::new(play::Puzzle::new(3, sys::now().day as usize)),
        "mb:merge" => Box::new(play::Merge::new()),
        "mb:bricks" => Box::new(play::Bricks::new()),
        "mb:pairs" => Box::new(play::Pairs::new(1)),
        "mb:four" => Box::new(play::Four::new(1)),
        "mb:about" => Box::new(About::new()),
        "mb:edit" => Box::new(apps::Editor::new(path)),
        "mb:calc" => Box::new(apps::Calc::new()),
        "mb:clock" => Box::new(apps::Clock::new()),
        "mb:calendar" => Box::new(apps::Calendar::new()),
        "mb:chars" => Box::new(apps::Chars::new()),
        "mb:sound" => Box::new(apps::Sound::new()),
        "mb:mines" => Box::new(games::Mines::new(0)),
        "mb:solitaire" => Box::new(games::Solitaire::new()),
        "mb:reversi" => Box::new(games::Reversi::new(1)),
        "mb:chess" => Box::new(games::Chess::new(1)),
        "mb:sudoku" => Box::new(games::Sudoku::new(0)),
        "mb:snake" => Box::new(games::Snake::new()),
        "mb:robots" => Box::new(games::Robots::new()),
        "mb:hangman" => Box::new(games::Hangman::new()),
        "mb:buggy" => Box::new(games::Buggy::new()),
        "mb:rain" => Box::new(games::Toy::new(false)),
        "mb:worms" => Box::new(games::Toy::new(true)),
        "mb:sheet" => Box::new(office::Sheet::new(path)),
        "mb:find" => Box::new(office::Find::new()),
        "mb:fans" => Box::new(office::Fans::new()),
        "mb:typing" => Box::new(office::Typing::new()),
        "mb:web" => Box::new(web::Web::new(path)),
        "mb:browser" => Box::new(XApp::browser(path)),
        "mb:x" => Box::new(XApp::script(path)),
        "mb:mail" => Box::new(talk::Mail::new()),
        "mb:rooms" => Box::new(talk::Rooms::new()),
        "mb:messenger" => Box::new(talk::Messenger::new()),
        "mb:music" => Box::new(apps::Music::new(path)),
        _ => return None,
    })
}

// --- pieces they share --------------------------------------------------------------
pub fn button(c: &mut Canvas, r: Rect, label: &str, l: &Look, on: bool) {
    let (face, ink) = if on { (l.accent, l.on_accent) } else { (mix(l.panel, l.text, 30), l.text) };
    c.chip(r, if on { mix(face, l.line, 40) } else { mix(l.panel, l.text, 62) });
    c.chip_in(r, 1, face);
    c.text_center(r, label, ink);
}
pub fn well(c: &mut Canvas, r: Rect, l: &Look) {
    c.chip(r, mix(l.well, l.text, 50));
    c.chip_in(r, 1, l.well);
}
pub fn meter(c: &mut Canvas, r: Rect, part: i32, of: i32, l: &Look) {
    well(c, r, l);
    let i = r.inset(4);
    let n = i.w / 6;
    let on = part.clamp(0, of) * n / of.max(1);
    for k in 0..n {
        c.fill(Rect::new(i.x + k * 6, i.y, 4, i.h), if k < on { l.accent } else { mix(l.well, l.dim, 60) });
    }
}

pub fn scroll_mark(c: &mut Canvas, r: Rect, top: i32, shown: i32, all: i32, l: &Look) {
    if all > shown.max(0) {
        let h = (r.h * shown / all).max(12);
        c.fill(r, mix(l.well, l.dim, 40));
        c.fill(Rect::new(r.x, r.y + (r.h - h) * top / (all - shown).max(1), r.w, h), l.dim);
    }
}

// --- Files --------------------------------------------------------------------------
struct Entry {
    name: String,
    dir: bool,
    size: u64,
}

struct Files {
    dir: PathBuf,
    past: Vec<PathBuf>,
    list: Vec<Entry>,
    error: String,
    sel: Vec<usize>,
    top: i32,
    shown: Rect,
    seen: Option<std::time::SystemTime>,
    looked: Instant,
    /// Copied or cut (true) files, for Paste.
    held: Option<(Vec<PathBuf>, bool)>,
    /// A name being typed: what for, and the text.
    prompt: Option<(&'static str, String)>,
    typed: (String, Instant),
    asks: Vec<Ask>,
    work: Option<std::process::Child>,
    hidden: bool,
    /// Room that is left where this folder is.
    free: Option<u64>,
}

const SIDE: i32 = 124;
const TOOLS: i32 = 34;
const BOX: (i32, i32) = (92, 78);

fn plural(n: usize) -> String {
    if n == 1 { "1 item".into() } else { format!("{} items", n) }
}

/// `name`, or with a number if there is one already.
pub fn free_name(dir: &Path, name: &str) -> Option<PathBuf> {
    let (stem, ext) = match name.rsplit_once('.') { Some((s, e)) if !s.is_empty() => (s, format!(".{}", e)), _ => (name, String::new()) };
    (1..1000).map(|i| dir.join(if i == 1 { name.to_string() } else { format!("{} {}{}", stem, i, ext) })).find(|p| std::fs::symlink_metadata(p).is_err())
}

pub fn size_text(n: u64) -> String {
    match n {
        0..=1023 => format!("{} bytes", n),
        1024..=1048575 => format!("{} KB", n / 1024),
        1048576..=1073741823 => format!("{:.1} MB", n as f64 / 1048576.0),
        _ => format!("{:.1} GB", n as f64 / 1073741824.0),
    }
}

impl Files {
    fn new(dir: PathBuf) -> Files {
        let mut f = Files {
            dir,
            past: vec![],
            list: vec![],
            error: String::new(),
            sel: vec![],
            top: 0,
            shown: Rect::new(0, 0, 500, 300),
            seen: None,
            looked: Instant::now(),
            held: None,
            prompt: None,
            typed: (String::new(), Instant::now()),
            asks: vec![],
            work: None,
            hidden: false,
            free: None,
        };
        f.read();
        f
    }

    /// Name, where it is, its picture, and the drive it is, if it is one.
    /// macOS volumes on the Mac's own disk. They are locked: the Mac's chip
    /// encrypts them, so Megabyte cannot read them. (The layout does not change
    /// while the computer runs, so this is looked up once.)
    fn mac_locked() -> &'static [String] {
        static V: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        V.get_or_init(|| {
            const APFS: &str = "7c3457ef-0000-11aa-aa11-00306543ecac";
            let o = std::process::Command::new("lsblk").args(["-rno", "PARTTYPE,FSTYPE,MOUNTPOINT,RM"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
            let t = o.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
            // an Apple APFS partition that is not removable and that we could not open
            let n = t.lines().filter(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                f.first().is_some_and(|p| p.eq_ignore_ascii_case(APFS)) && f.get(3) == Some(&"0") && f.get(2).is_none()
            }).count();
            (0..n.min(1)).map(|_| "macOS".to_string()).collect()
        })
    }
    fn places() -> Vec<(String, PathBuf, &'static str, Option<crate::drives::Drive>)> {
        let h = home();
        let mut v = vec![(crate::words::home().to_string(), h.clone(), "dir", None)];
        for (n, k) in [("Desktop", "dir"), ("Documents", "file"), ("Pictures", "image"), ("Music", "audio"), ("Videos", "video"), ("Downloads", "dir")] {
            if h.join(n).is_dir() {
                v.push((n.into(), h.join(n), k, None));
            }
        }
        let drives = crate::drives::now();
        v.extend(drives.iter().filter(|d| d.kind != "blank").map(|d| (d.name.clone(), if d.folder.is_empty() { d.dev.clone().into() } else { d.folder.clone().into() }, d.icon(), Some(d.clone()))));
        for d in ["/media", "/mnt"] {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                // (the folders of sticks are in one of the user's: they are there already)
                let full = std::fs::read_dir(e.path()).is_ok_and(|r| r.flatten().any(|f| !drives.iter().any(|d| Path::new(&d.folder) == f.path())));
                if full && !drives.iter().any(|d| Path::new(&d.folder) == e.path()) {
                    v.push((e.file_name().to_string_lossy().into_owned(), e.path(), "dir", None));
                }
            }
        }
        for name in Files::mac_locked() {
            v.push((name.clone(), h.clone(), "locked", None));
        }
        v.push(("Computer".into(), "/".into(), "dir", None));
        v
    }

    fn read(&mut self) {
        let keep: Vec<String> = self.sel.iter().filter_map(|i| self.list.get(*i)).map(|e| e.name.clone()).collect();
        self.list.clear();
        self.error.clear();
        self.seen = std::fs::metadata(&self.dir).and_then(|m| m.modified()).ok();
        self.free = sys::room(&self.dir);
        match std::fs::read_dir(&self.dir) {
            Err(e) => self.error = format!("This folder cannot be opened: {}", e),
            Ok(d) => {
                for e in d.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if self.hidden || !name.starts_with('.') {
                        let m = std::fs::metadata(e.path());
                        self.list.push(Entry { name, dir: m.as_ref().is_ok_and(|m| m.is_dir()), size: m.map_or(0, |m| m.len()) });
                    }
                }
            }
        }
        self.list.sort_by_key(|e| (!e.dir, e.name.to_lowercase()));
        self.sel = (0..self.list.len()).filter(|i| keep.contains(&self.list[*i].name)).collect();
    }

    fn go(&mut self, d: PathBuf) {
        if d != self.dir {
            self.past.push(std::mem::replace(&mut self.dir, d));
            self.sel.clear();
            self.list.clear();
            self.top = 0;
            self.read();
        }
    }

    fn up(&mut self) {
        if let Some(p) = self.dir.parent().map(Path::to_path_buf) {
            let from = self.dir.file_name().map(|n| n.to_string_lossy().into_owned());
            self.go(p);
            self.sel = self.list.iter().position(|e| Some(&e.name) == from.as_ref()).into_iter().collect();
            self.show_sel();
        }
    }

    fn back(&mut self) {
        if let Some(p) = self.past.pop() {
            self.go(p);
            self.past.pop();
        }
    }

    fn columns(&self) -> i32 {
        ((self.shown.w - 14) / BOX.0).max(1)
    }

    fn chosen(&self) -> Vec<PathBuf> {
        self.sel.iter().filter_map(|i| self.list.get(*i)).map(|e| self.dir.join(&e.name)).collect()
    }

    fn open(&mut self) {
        for p in self.chosen() {
            if p.is_dir() {
                return self.go(p);
            }
            self.asks.push(Ask::Open(p, false));
        }
    }

    fn select(&mut self, i: usize) {
        self.sel = if self.list.is_empty() { vec![] } else { vec![i.min(self.list.len() - 1)] };
        self.show_sel();
    }

    fn show_sel(&mut self) {
        if let Some(i) = self.sel.last() {
            let y = *i as i32 / self.columns() * BOX.1;
            self.top = self.top.min(y).max(y + BOX.1 + 8 - self.shown.h).max(0);
        }
    }

    fn scroll(&mut self, n: i32) {
        let rows = (self.list.len() as i32 + self.columns() - 1) / self.columns();
        self.top = (self.top + n).min(rows * BOX.1 + 12 - self.shown.h).max(0);
    }

    /// Copy, move or throw away in the background; the folder is read again after.
    fn run(&mut self, argv: &[&str], files: &[PathBuf], to: Option<&Path>) {
        let mut c = Command::new(argv[0]);
        c.args(&argv[1..]).args(files).args(to).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        match c.spawn() {
            Ok(p) => self.work = Some(p),
            Err(e) => self.asks.push(Ask::Note("Files".into(), format!("{}: {}", argv[0], e))),
        }
    }

    fn act(&mut self, what: &str) {
        let files = self.chosen();
        match what {
            "open" => self.open(),
            "with" => self.asks.extend(files.into_iter().take(1).map(|f| Ask::Open(f, true))),
            "copy" | "cut" if !files.is_empty() => {
                self.asks.push(Ask::Clip(files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join("\n")));
                self.held = Some((files, what == "cut"));
            }
            "paste" => {
                if let Some((files, cut)) = self.held.clone() {
                    let here = self.dir.clone();
                    if cut {
                        self.held = None;
                        self.run(&["mv", "-n", "--"], &files, Some(&here));
                    } else {
                        self.run(&["cp", "-a", "--backup=numbered", "--"], &files, Some(&here));
                    }
                }
            }
            "earlier" => self.asks.extend(files.into_iter().take(1).map(|f| Ask::With("mb:rewind", f))),
            "shortcut" => {
                let desk = home().join("Desktop");
                let _ = std::fs::create_dir_all(&desk);
                let n = files.iter().filter(|f| f.parent() != Some(&desk)).filter(|f| free_name(&desk, &f.file_name().unwrap_or_default().to_string_lossy()).is_some_and(|to| std::os::unix::fs::symlink(f, to).is_ok())).count();
                self.asks.push(Ask::Tell("Files".into(), if n > 0 { "The shortcut is on the desktop." } else { "It is on the desktop already." }.into()));
            }
            "share" => self.asks.extend(files.first().map(|f| Ask::Run("Share".into(), "Shared Folders".into(), vec!["/usr/lib/kilobyte/apps/share".into(), f.display().to_string()]))),
            "phone" => self.asks.extend(files.into_iter().filter(|f| f.is_file()).map(|f| Ask::With("mb:phone", f))),
            "trash" if !files.is_empty() => self.asks.push(Ask::Discard(files)),
            "rename" => {
                if let Some(e) = self.sel.first().and_then(|i| self.list.get(*i)) {
                    self.prompt = Some(("Rename to", e.name.clone()));
                }
            }
            "folder" => self.prompt = Some(("New folder", String::new())),
            "hidden" => {
                self.hidden = !self.hidden;
                self.read();
            }
            "terminal" => self.asks.push(Ask::Start(format!("Terminal:{}", self.dir.display()))),
            "all" => self.sel = (0..self.list.len()).collect(),
            _ => {}
        }
    }

    fn finish_prompt(&mut self) {
        let Some((what, name)) = self.prompt.take() else { return };
        let name = name.trim();
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            return;
        }
        let to = self.dir.join(name);
        let done = if std::fs::symlink_metadata(&to).is_ok() {
            if self.chosen().first() == Some(&to) {
                return;
            }
            Err(format!("\"{}\" is already there.", name))
        } else if what == "New folder" {
            std::fs::create_dir(&to).map_err(|e| e.to_string())
        } else {
            self.chosen().first().map_or(Ok(()), |f| std::fs::rename(f, &to).map_err(|e| e.to_string()))
        };
        if let Err(e) = done {
            self.asks.push(Ask::Note("Files".into(), e));
        }
        self.read();
        self.sel = self.list.iter().position(|e| e.name == name).into_iter().collect();
        self.show_sel();
    }

    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x - self.shown.x - 6, y - self.shown.y - 6 + self.top);
        let cols = self.columns();
        if x < 0 || y < 0 || x / BOX.0 >= cols || x % BOX.0 > BOX.0 - 6 || y % BOX.1 > BOX.1 - 4 {
            return None;
        }
        let i = (y / BOX.1 * cols + x / BOX.0) as usize;
        (i < self.list.len()).then_some(i)
    }
}

impl Native for Files {
    fn title(&self) -> String {
        if self.dir == home() { crate::words::home().into() } else { self.dir.file_name().map_or("Computer".into(), |n| n.to_string_lossy().into_owned()) }
    }
    fn size(&self) -> (i32, i32) {
        (SIDE + 5 * BOX.0 + 18, 400)
    }
    fn shows(&self) -> Option<PathBuf> {
        Some(self.dir.clone())
    }
    fn leave(&mut self, p: &Path) {
        self.past.retain(|d| !d.starts_with(p));
        if self.dir.starts_with(p) {
            self.go(home());
            self.past.retain(|d| !d.starts_with(p));
        }
    }

    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        self.shown = Rect::new(SIDE, TOOLS, r.w - SIDE, r.h - TOOLS - 22);
        c.fill(r, l.panel);
        // the tools: back, up, where this is, new folder
        button(c, Rect::new(r.x + 6, r.y + 5, 28, 24), "←", l, false);
        button(c, Rect::new(r.x + 38, r.y + 5, 28, 24), "↑", l, false);
        let p = Rect::new(r.x + 72, r.y + 5, r.w - 72 - 100, 24);
        well(c, p, l);
        let mut path = self.dir.display().to_string();
        if let Ok(rest) = self.dir.strip_prefix(home()) {
            path = if rest.as_os_str().is_empty() { crate::words::home().into() } else { format!("{} / {}", crate::words::home(), rest.display().to_string().replace('/', " / ")) };
        }
        c.text_fit(p.x + 8, p.y + 4, p.w - 16, &path, l.text);
        button(c, Rect::new(r.right() - 94, r.y + 5, 88, 24), "New folder", l, false);
        // places
        for (i, (name, dir, icon, drive)) in Files::places().iter().enumerate() {
            let q = Rect::new(r.x + 5, r.y + TOOLS + 2 + i as i32 * 24, SIDE - 10, 22);
            if *dir == self.dir {
                c.chip(q, l.accent);
            }
            icons::draw(c, q.x + 4, q.y + 3, 1, if *icon == "locked" { "Lock" } else { icon }, "", "");
            let ink = if *dir == self.dir { l.on_accent } else { l.text };
            crate::words::raw(|| c.text_fit(q.x + 25, q.y + 3, q.w - if drive.is_some() { 46 } else { 28 }, name, ink));
            if drive.is_some() {
                // take it out: a triangle over a line
                let (x, y) = (q.right() - 15, q.y + 6);
                (0..5).for_each(|k| c.fill(Rect::new(x + 4 - k, y + k, 2 * k + 1, 1), ink));
                c.fill(Rect::new(x, y + 7, 9, 2), ink);
            }
        }
        // the files
        let v = self.shown.shift(r.x, r.y);
        c.fill(v, l.well);
        c.fill(Rect::new(v.x, v.y, v.w, 1), l.line);
        c.fill(Rect::new(v.x, v.y, 1, v.h), l.line);
        let old = c.push_clip(v.inset(1));
        let cols = self.columns();
        for (i, e) in self.list.iter().enumerate() {
            let b = Rect::new(v.x + 6 + i as i32 % cols * BOX.0, v.y + 6 + i as i32 / cols * BOX.1 - self.top, BOX.0 - 6, BOX.1 - 4);
            if !b.hits(c.clip()) {
                continue;
            }
            let on = self.sel.contains(&i);
            if on {
                c.chip(b, l.accent);
            }
            icons::draw(c, b.x + (b.w - 32) / 2, b.y + 4, 2, icons::file_kind(&e.name, e.dir), "", "");
            for (k, t) in name_lines(&e.name, b.w - 4).iter().enumerate() {
                c.text(b.x + (b.w - text_width(t)) / 2, b.y + 39 + 15 * k as i32, t, if on { l.on_accent } else { l.text });
            }
        }
        if self.list.is_empty() {
            c.text_center(v, if self.error.is_empty() { "Nothing in here" } else { &self.error }, l.dim);
        }
        let rows = (self.list.len() as i32 + cols - 1) / cols;
        scroll_mark(c, Rect::new(v.right() - 6, v.y + 1, 5, v.h - 2), self.top, v.h, rows * BOX.1 + 12, l);
        c.set_clip(old);
        // below: what is chosen, or a name being typed
        let b = Rect::new(r.x, r.bottom() - 22, r.w, 22);
        c.fill(Rect::new(b.x, b.y, b.w, 1), l.line);
        if let Some((what, text)) = &self.prompt {
            c.fill(b, l.accent);
            let x = c.text(b.x + 8, b.y + 3, &format!("{}: {}", what, text), l.on_accent);
            c.fill(Rect::new(x + 1, b.y + 5, 2, 13), l.on_accent);
            let t = "Enter: done   Esc: cancel";
            c.text(b.right() - text_width(t) - 8, b.y + 3, t, l.on_accent);
        } else {
            let t = match &self.sel[..] {
                [] => plural(self.list.len()),
                [i] if *i < self.list.len() => {
                    let e = &self.list[*i];
                    format!("{}   {}", e.name, if e.dir { "folder".into() } else { size_text(e.size) })
                }
                s => format!("{} chosen", plural(s.len())),
            };
            c.text_fit(b.x + 8, b.y + 3, b.w - 130, &t, l.dim);
            if self.work.is_none() {
                if let Some(n) = self.free {
                    let t = format!("{} free", size_text(n));
                    c.text(b.right() - text_width(&t) - 8, b.y + 3, &t, l.dim);
                }
            }
            if self.work.is_some() {
                c.text(b.right() - 80, b.y + 3, "Working…", l.accent);
            }
        }
    }

    fn key(&mut self, k: &Key) -> bool {
        if let Some((_, t)) = &mut self.prompt {
            match k.sym {
                Sym::Char(c) if k.mods & CTRL == 0 => t.push(c),
                Sym::Backspace => {
                    t.pop();
                }
                Sym::Enter => self.finish_prompt(),
                Sym::Esc => self.prompt = None,
                _ => {}
            }
            return true;
        }
        let i = self.sel.last().copied();
        let cols = self.columns() as usize;
        match k.sym {
            Sym::Enter => self.open(),
            Sym::Backspace => self.up(),
            Sym::Left if k.mods & 8 != 0 => self.back(),
            Sym::Left => self.select(i.map_or(0, |i| i.saturating_sub(1))),
            Sym::Right => self.select(i.map_or(0, |i| i + 1)),
            Sym::Up => self.select(i.map_or(0, |i| if i >= cols { i - cols } else { i })),
            Sym::Down => self.select(i.map_or(0, |i| if i + cols < self.list.len() { i + cols } else { i })),
            Sym::Home => self.select(0),
            Sym::End => self.select(usize::MAX),
            Sym::PageUp => self.scroll(-self.shown.h),
            Sym::PageDown => self.scroll(self.shown.h),
            Sym::Delete => self.act("trash"),
            Sym::F(2) => self.act("rename"),
            Sym::F(5) => self.read(),
            Sym::F(7) => self.act("folder"),
            Sym::Esc => self.sel.clear(),
            Sym::Char(c) if k.mods & CTRL != 0 => self.act(match c.to_ascii_lowercase() {
                'c' => "copy",
                'x' => "cut",
                'v' => "paste",
                'a' => "all",
                'h' => "hidden",
                _ => "",
            }),
            Sym::Char(c) => {
                if self.typed.1.elapsed() > Duration::from_millis(900) {
                    self.typed.0.clear();
                }
                self.typed.0.extend(c.to_lowercase());
                self.typed.1 = Instant::now();
                if let Some(i) = self.list.iter().position(|e| e.name.to_lowercase().starts_with(&self.typed.0)) {
                    self.select(i);
                }
            }
            _ => return false,
        }
        true
    }

    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(b) if y >= TOOLS && x >= SIDE => {
                self.prompt = None;
                match self.at(x, y) {
                    Some(i) if b == 1 || !self.sel.contains(&i) => self.sel = vec![i],
                    None => self.sel.clear(),
                    _ => {}
                }
                if b == 3 {
                    let item = |t: &str, a: &str| (t.to_string(), a.to_string());
                    let mut v = vec![];
                    if self.sel.is_empty() {
                        v.extend([item("New folder", "folder"), item(if self.hidden { "Hide hidden files" } else { "Show hidden files" }, "hidden")]);
                    } else {
                        v.extend([item("Open", "open"), item("Open with…", "with"), item("Copy", "copy"), item("Cut", "cut"), item("Rename", "rename"), item("Throw away", "trash"), item("Earlier versions…", "earlier"), item("Send to my phone", "phone"), item("Shortcut on the desktop", "shortcut")]);
                        if self.sel.len() == 1 && self.list.get(self.sel[0]).is_some_and(|e| e.dir) {
                            v.push(item("Share in the network…", "share"));
                        }
                    }
                    if self.held.is_some() {
                        v.push(item("Paste", "paste"));
                    }
                    self.asks.push(Ask::Menu(v));
                }
            }
            Mouse::Double if y >= TOOLS && x >= SIDE => {
                if self.at(x, y).is_some() {
                    self.open();
                }
            }
            Mouse::Down(1) if y < TOOLS => match x {
                6..=33 => self.back(),
                38..=65 => self.up(),
                x if x > r.w - 94 => self.act("folder"),
                _ => {}
            },
            Mouse::Down(1) => {
                match Files::places().into_iter().nth(((y - TOOLS - 2) / 24) as usize) {
                    Some((_, _, "locked", _)) => self.asks.push(Ask::Note("macOS".into(), "This is the Mac's own disk with macOS on it. It is locked: the Mac's security chip encrypts it, and only macOS can open it, so Megabyte cannot read it. To move files across, keep them on a drive formatted as exFAT, or copy them while you are in macOS.".into())),
                    Some((_, _, _, Some(d))) if x > SIDE - 24 => self.asks.push(Ask::Start(format!("Drive:eject:{}", d.dev))),
                    Some((_, _, _, Some(d))) if d.folder.is_empty() => self.asks.push(Ask::Start(format!("Drive:open:{}", d.dev))),
                    Some((_, d, ..)) => self.go(d),
                    None => {}
                }
            }
            Mouse::Wheel(n) => self.scroll(n * 16),
            _ => return false,
        }
        true
    }

    fn menu(&mut self, a: &str) {
        self.act(a);
    }

    fn tick(&mut self) -> bool {
        if let Some(p) = &mut self.work {
            if let Ok(Some(s)) = p.try_wait() {
                self.work = None;
                if !s.success() {
                    self.asks.push(Ask::Note("Files".into(), "Not everything could be done (is there room, and may you write here?)".into()));
                }
                self.read();
                return true;
            }
        }
        if self.looked.elapsed() > Duration::from_secs(2) {
            self.looked = Instant::now();
            if std::fs::metadata(&self.dir).and_then(|m| m.modified()).ok() != self.seen {
                self.read();
                return true;
            }
        }
        false
    }

    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}

/// A file's name on at most two lines.
pub fn name_lines(name: &str, w: i32) -> Vec<String> {
    if text_width(name) <= w {
        return vec![name.into()];
    }
    let mut n = 0;
    let mut used = 0;
    let mut space = None;
    for (i, ch) in name.char_indices() {
        used += crate::font::ui().glyph(ch).w + 1;
        if used > w {
            break;
        }
        n = i + ch.len_utf8();
        if matches!(ch, ' ' | '-' | '_' | '.') {
            space = Some(n);
        }
    }
    let cut = space.filter(|s| *s * 2 > n).unwrap_or(n);
    vec![name[..cut].trim_end().into(), fit(name[cut..].trim_start(), w)]
}

// --- the picture viewer ----------------------------------------------------------------
pub type Picture = (i32, i32, Vec<Color>);

/// Read any picture with ffmpeg, at most `w` x `h` large.
pub fn decode(path: &Path, w: i32, h: i32) -> Option<Picture> {
    // (see-through parts lie on light paper: on black, dark drawings vanish)
    let scale = format!("format=rgba,scale='min({},iw)':'min({},ih)':force_original_aspect_ratio=decrease:flags=area", w, h);
    let out = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-vf", &scale, "-frames:v", "1", "-pix_fmt", "rgba", "-f", "image2pipe", "-vcodec", "pam", "-"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    pam(&out.stdout)
}

const PAPER: Color = 0xe6e2ee;
/// A PAM picture with four bytes a pixel.
fn pam(d: &[u8]) -> Option<Picture> {
    let end = b"ENDHDR\n";
    let at = d.windows(end.len()).take(400).position(|w| w == end)? + end.len();
    let head = String::from_utf8_lossy(&d[..at]).into_owned();
    let n = |k: &str| head.lines().find_map(|l| l.strip_prefix(k)?.trim().parse::<i32>().ok());
    let (w, h) = (n("WIDTH ")?, n("HEIGHT ")?);
    let px = d[at..].get(..(w as usize).checked_mul(h as usize)?.checked_mul(4)?)?;
    Some((w, h, px.chunks_exact(4).map(|p| {
        let c = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
        if p[3] == 255 { c } else { mix(PAPER, c, p[3] as u32 * 256 / 255) }
    }).collect()))
}

pub fn ppm(d: &[u8]) -> Option<Picture> {
    let mut parts = d.splitn(4, |b| b.is_ascii_whitespace());
    let mut n = || std::str::from_utf8(parts.next()?).ok().map(String::from);
    if n()? != "P6" {
        return None;
    }
    let (w, h): (i32, i32) = (n()?.parse().ok()?, n()?.parse().ok()?);
    let px = d.get(d.len().checked_sub((w * h * 3) as usize)?..)?;
    Some((w, h, px.chunks_exact(3).map(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect()))
}

struct View {
    files: Vec<PathBuf>,
    at: usize,
    pic: Option<Picture>,
    wait: Option<Receiver<Option<Picture>>>,
    zoom: i32,
    pan: (i32, i32),
    drag: Option<(i32, i32)>,
    message: String,
    asks: Vec<Ask>,
}

impl View {
    fn new(path: Option<&Path>) -> View {
        let p = path.map_or_else(|| home().join("Pictures"), Path::to_path_buf);
        let dir = if p.is_dir() { p.clone() } else { p.parent().map_or_else(home, Path::to_path_buf) };
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.retain(|f| *f == p || icons::file_kind(&f.to_string_lossy(), f.is_dir()) == "image");
        files.sort();
        let at = files.iter().position(|f| *f == p).unwrap_or(0);
        let mut v = View { files, at, pic: None, wait: None, zoom: 0, pan: (0, 0), drag: None, message: String::new(), asks: vec![] };
        v.load();
        v
    }

    fn load(&mut self) {
        self.pic = None;
        self.zoom = 0;
        self.pan = (0, 0);
        let Some(f) = self.files.get(self.at).cloned() else {
            self.message = "No pictures here yet. Screenshots (Print) and Pixel Paint put theirs in Pictures.".into();
            return;
        };
        self.message = "Opening…".into();
        let (tx, rx) = channel();
        std::thread::spawn(move || tx.send(decode(&f, 2400, 2400)));
        self.wait = Some(rx);
    }

    fn step(&mut self, n: i32) {
        if self.files.len() > 1 {
            self.at = (self.at as i32 + n).rem_euclid(self.files.len() as i32) as usize;
            self.load();
        }
    }

    fn act(&mut self, x: usize) {
        match x {
            0 => self.step(-1),
            1 => self.step(1),
            2 => self.zoom = (self.zoom - 1).max(0),
            3 => self.zoom = (self.zoom + 1).min(8),
            _ => {
                if let Some(f) = self.files.get(self.at) {
                    self.asks.push(Ask::Set("picture", f.display().to_string()));
                    self.asks.push(Ask::Set("wallpaper", "picture".into()));
                }
            }
        }
    }
}

const VIEW_TOOLS: [(&str, i32); 5] = [("←", 30), ("→", 30), ("-", 30), ("+", 30), ("As wallpaper", 110)];

impl Native for View {
    fn title(&self) -> String {
        self.files.get(self.at).and_then(|f| f.file_name()).map_or("Pictures".into(), |n| n.to_string_lossy().into_owned())
    }
    fn size(&self) -> (i32, i32) {
        (640, 460)
    }
    fn shows(&self) -> Option<PathBuf> {
        self.files.get(self.at).cloned()
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let v = Rect::new(r.x, r.y, r.w, r.h - 34);
        c.fill(v, l.line);
        if let Some((w, h, px)) = &self.pic {
            // zoom 0 fits the window (whole numbers when enlarged); 1.. are pixels one to n
            let (tw, th) = if self.zoom > 0 {
                (w * self.zoom, h * self.zoom)
            } else if *w <= v.w && *h <= v.h {
                let n = (v.w / w).min(v.h / h).clamp(1, 8);
                (w * n, h * n)
            } else if v.w as i64 * *h as i64 <= v.h as i64 * *w as i64 {
                (v.w, (v.w as i64 * *h as i64 / *w as i64) as i32)
            } else {
                ((v.h as i64 * *w as i64 / *h as i64) as i32, v.h)
            };
            let most = ((tw - v.w).max(0) / 2, (th - v.h).max(0) / 2);
            self.pan = (self.pan.0.clamp(-most.0, most.0), self.pan.1.clamp(-most.1, most.1));
            let old = c.push_clip(v);
            c.stretch(px, *w, *h, Rect::new(v.x + (v.w - tw) / 2 + self.pan.0, v.y + (v.h - th) / 2 + self.pan.1, tw, th));
            c.set_clip(old);
        } else {
            for (i, t) in wrap(&self.message, v.w - 40).iter().enumerate() {
                c.text_center(Rect::new(v.x, v.y + v.h / 2 - 10 + 17 * i as i32, v.w, 16), t, 0xa79fc4);
            }
        }
        let b = Rect::new(r.x, r.bottom() - 34, r.w, 34);
        c.fill(b, l.panel);
        let mut x = b.x + 6;
        for (t, w) in VIEW_TOOLS {
            button(c, Rect::new(x, b.y + 5, w, 24), t, l, false);
            x += w + 5;
        }
        if let Some((w, h, _)) = &self.pic {
            c.text_fit(x + 8, b.y + 9, b.right() - x - 14, &format!("{} x {}   {} of {}", w, h, self.at + 1, self.files.len()), l.dim);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Left | Sym::PageUp | Sym::Backspace => self.act(0),
            Sym::Right | Sym::PageDown | Sym::Char(' ') => self.act(1),
            Sym::Char('-') => self.act(2),
            Sym::Char('+' | '=') => self.act(3),
            Sym::Char('0') => self.zoom = 0,
            Sym::Char('w') => self.act(4),
            Sym::Esc | Sym::Char('q') => self.asks.push(Ask::Close),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(1) if y >= r.h - 34 => {
                let mut at = 6;
                for (i, (_, w)) in VIEW_TOOLS.iter().enumerate() {
                    if (at..at + w).contains(&x) {
                        self.act(i);
                        return true;
                    }
                    at += w + 5;
                }
            }
            Mouse::Down(1) => self.drag = Some((x - self.pan.0, y - self.pan.1)),
            Mouse::Up(1) => self.drag = None,
            Mouse::Move => match self.drag {
                Some((a, b)) => self.pan = (x - a, y - b),
                None => return false,
            },
            Mouse::Wheel(n) => self.act(if n > 0 { 2 } else { 3 }),
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        match self.wait.as_ref().map(|w| w.try_recv()) {
            Some(Ok(p)) => {
                self.wait = None;
                if p.is_none() {
                    self.message = "This picture cannot be read.".into();
                }
                self.pic = p;
                true
            }
            _ => false,
        }
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}

// --- Pixel Paint ---------------------------------------------------------------------------
const COLOURS: [Color; 32] = [
    0x000000, 0x1b1726, 0x3a3042, 0x6c6880, 0xb9b6c6, 0xffffff, 0xf4e7c8, 0xd9b38c, 0x5a2d1c, 0xa8683a, 0xf08a3c, 0xffd35c, 0xffffa3, 0xc6e06a, 0x5cb85c, 0x2f7d4a,
    0x14423a, 0x2a9d8f, 0x46c6d6, 0xa8e4ee, 0x3f6fe0, 0x23357a, 0x15173f, 0x4b2a7a, 0x9b7bf0, 0xd6b8ff, 0xe0609f, 0xff9ec4, 0xe0455a, 0x8c1f3f, 0xff6b4a, 0x808080,
];
const EMPTY: Color = 0xff000000;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pen,
    Line,
    Box,
    Fill,
    Pick,
    Rubber,
}
const PAINT_TOOLS: [(Tool, &str); 6] = [(Tool::Pen, "Pen"), (Tool::Line, "Line"), (Tool::Box, "Box"), (Tool::Fill, "Fill"), (Tool::Pick, "Pick"), (Tool::Rubber, "Rubber")];

struct Paint {
    w: i32,
    h: i32,
    px: Vec<Color>,
    undo: Vec<(i32, i32, Vec<Color>)>,
    tool: Tool,
    colour: Color,
    from: Option<(i32, i32)>,
    last: (i32, i32),
    grid: bool,
    saved: bool,
    asks: Vec<Ask>,
}

impl Paint {
    fn new() -> Paint {
        Paint { w: 32, h: 32, px: vec![EMPTY; 1024], undo: vec![], tool: Tool::Pen, colour: COLOURS[28], from: None, last: (0, 0), grid: true, saved: true, asks: vec![] }
    }
    fn field(&self, r: Rect) -> (i32, i32, i32) {
        let (aw, ah) = (r.w - 104, r.h - 74);
        let n = (aw / self.w).min(ah / self.h).max(1);
        (92 + (aw - self.w * n) / 2 + 6, 8 + (ah - self.h * n) / 2, n)
    }
    fn dot(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = if self.tool == Tool::Rubber { EMPTY } else { self.colour };
        }
    }
    fn stroke(&mut self, a: (i32, i32), b: (i32, i32)) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
        for i in 0..=n {
            let at = |p: i32, q: i32| p + ((q - p) * i * 2 + (q - p).signum() * n) / (2 * n);
            self.dot(at(a.0, b.0), at(a.1, b.1));
        }
    }
    fn shape(&mut self, a: (i32, i32), b: (i32, i32)) {
        if self.tool == Tool::Line {
            return self.stroke(a, b);
        }
        for (p, q) in [(a, (b.0, a.1)), ((b.0, a.1), b), (b, (a.0, b.1)), ((a.0, b.1), a)] {
            self.stroke(p, q);
        }
    }
    fn flood(&mut self, x: i32, y: i32) {
        let old = self.px[(y * self.w + x) as usize];
        if old == self.colour {
            return;
        }
        let mut todo = vec![(x, y)];
        while let Some((x, y)) = todo.pop() {
            if x >= 0 && y >= 0 && x < self.w && y < self.h && self.px[(y * self.w + x) as usize] == old {
                self.px[(y * self.w + x) as usize] = self.colour;
                todo.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
            }
        }
    }
    fn remember(&mut self) {
        self.undo.push((self.w, self.h, self.px.clone()));
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.saved = false;
    }
    fn size_to(&mut self, n: i32) {
        self.remember();
        let mut px = vec![EMPTY; (n * n) as usize];
        for y in 0..n.min(self.h) {
            for x in 0..n.min(self.w) {
                px[(y * n + x) as usize] = self.px[(y * self.w + x) as usize];
            }
        }
        (self.w, self.h, self.px) = (n, n, px);
    }
    fn act(&mut self, i: usize) {
        match i {
            0 => {
                self.remember();
                self.px.fill(EMPTY);
            }
            1 => {
                if let Some((w, h, p)) = self.undo.pop() {
                    (self.w, self.h, self.px) = (w, h, p);
                }
            }
            2 => self.grid = !self.grid,
            3 => self.size_to(match self.w { 16 => 32, 32 => 48, 48 => 64, _ => 16 }),
            _ => self.save(),
        }
    }
    /// A PNG with every pixel eight times as large; empty ones see-through.
    fn save(&mut self) {
        let dir = home().join("Pictures");
        let _ = std::fs::create_dir_all(&dir);
        let Some(path) = (1..10000).map(|i| dir.join(format!("Pixels-{}.png", i))).find(|p| !p.exists()) else { return };
        let n = 8;
        let mut big = Vec::with_capacity((self.w * self.h * n * n) as usize);
        for y in 0..self.h * n {
            for x in 0..self.w * n {
                let p = self.px[(y / n * self.w + x / n) as usize];
                big.push(if p == EMPTY { 0 } else { p | 0xff000000 });
            }
        }
        let t = match std::fs::write(&path, png::encode(&big, self.w * n, self.h * n, true)) {
            Ok(()) => {
                self.saved = true;
                format!("Saved as Pictures / {}", path.file_name().unwrap_or_default().to_string_lossy())
            }
            Err(e) => format!("Not saved: {}", e),
        };
        self.asks.push(Ask::Note("Pixel Paint".into(), t));
    }
    fn actions(&self) -> [String; 5] {
        ["New".into(), "Undo".into(), "Grid".into(), format!("{} x {}", self.w, self.h), "Save".into()]
    }
}

impl Native for Paint {
    fn title(&self) -> String {
        format!("Pixel Paint{}", if self.saved { "" } else { " •" })
    }
    fn size(&self) -> (i32, i32) {
        (104 + 32 * 12, 74 + 32 * 12)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        for (i, (t, name)) in PAINT_TOOLS.iter().enumerate() {
            button(c, Rect::new(r.x + 8, r.y + 8 + i as i32 * 28, 76, 25), name, l, *t == self.tool);
        }
        for (i, name) in self.actions().iter().enumerate() {
            button(c, Rect::new(r.x + 8, r.y + 188 + i as i32 * 28, 76, 25), name, l, i == 2 && self.grid);
        }
        let (fx, fy, n) = self.field(r);
        let f = Rect::new(r.x + fx, r.y + fy, self.w * n, self.h * n);
        c.fill(f.inset(-2), l.line);
        for y in 0..self.h {
            for x in 0..self.w {
                let p = self.px[(y * self.w + x) as usize];
                let q = Rect::new(f.x + x * n, f.y + y * n, n, n);
                if p == EMPTY {
                    c.fill(q, if (x + y) & 1 == 0 { 0xcfcad8 } else { 0xe2deea });
                } else {
                    c.fill(q, p);
                }
                if self.grid && n > 5 {
                    let g = if x % 8 == 7 || y % 8 == 7 { 70 } else { 26 };
                    c.shade(Rect::new(q.x, q.bottom() - 1, n, 1), 0x3a3042, if y % 8 == 7 { g } else { 26 });
                    c.shade(Rect::new(q.right() - 1, q.y, 1, n), 0x3a3042, if x % 8 == 7 { g } else { 26 });
                }
            }
        }
        if let (Some(a), Tool::Line | Tool::Box) = (self.from, self.tool) {
            let mut ghost = Paint { px: vec![EMPTY; self.px.len()], undo: vec![], asks: vec![], ..*self };
            ghost.shape(a, self.last);
            for (i, p) in ghost.px.iter().enumerate().filter(|(_, p)| **p != EMPTY) {
                c.fill(Rect::new(f.x + i as i32 % self.w * n, f.y + i as i32 / self.w * n, n, n), *p);
            }
        }
        let y = r.bottom() - 58;
        c.fill(Rect::new(r.x + 8, y, 52, 50), l.line);
        c.fill(Rect::new(r.x + 10, y + 2, 48, 46), self.colour);
        for (i, p) in COLOURS.iter().enumerate() {
            let q = Rect::new(r.x + 68 + i as i32 % 16 * 25, y + i as i32 / 16 * 26, 23, 24);
            c.fill(q, if *p == self.colour { l.text } else { l.line });
            c.fill(q.inset(2), *p);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Char('z') if k.mods & CTRL != 0 => self.act(1),
            Sym::Char('s') if k.mods & CTRL != 0 => self.save(),
            Sym::Char(c) => match "plbfcr".find(c) {
                Some(i) => self.tool = PAINT_TOOLS[i].0,
                None if c == 'g' => self.act(2),
                None => return false,
            },
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        let (fx, fy, n) = self.field(r);
        let p = ((x - fx).div_euclid(n), (y - fy).div_euclid(n));
        let on = p.0 >= 0 && p.1 >= 0 && p.0 < self.w && p.1 < self.h;
        match m {
            Mouse::Down(1) | Mouse::Double if x < 88 && y < 8 + 28 * 6 => {
                if let Some(t) = PAINT_TOOLS.get(((y - 8).max(0) / 28) as usize) {
                    self.tool = t.0;
                }
            }
            Mouse::Down(1) | Mouse::Double if x < 88 && (188..188 + 28 * 5).contains(&y) => self.act(((y - 188) / 28) as usize),
            Mouse::Down(1) | Mouse::Double if y >= r.h - 58 => {
                let (i, j) = ((x - 68).div_euclid(25), (y - r.h + 58) / 26);
                if (0..16).contains(&i) && j < 2 {
                    self.colour = COLOURS[(j * 16 + i) as usize];
                }
            }
            Mouse::Down(3) if on => {
                let q = self.px[(p.1 * self.w + p.0) as usize];
                if q != EMPTY {
                    self.colour = q;
                }
            }
            Mouse::Down(1) | Mouse::Double if on => {
                self.last = p;
                match self.tool {
                    Tool::Pick => return self.mouse(Mouse::Down(3), x, y, r),
                    Tool::Fill => {
                        self.remember();
                        self.flood(p.0, p.1);
                    }
                    t => {
                        self.remember();
                        self.from = Some(p);
                        if matches!(t, Tool::Pen | Tool::Rubber) {
                            self.dot(p.0, p.1);
                        }
                    }
                }
            }
            Mouse::Move if self.from.is_some() && p != self.last => {
                if matches!(self.tool, Tool::Pen | Tool::Rubber) {
                    self.stroke(self.last, p);
                }
                self.last = p;
            }
            Mouse::Up(1) => {
                if let (Some(a), Tool::Line | Tool::Box) = (self.from.take(), self.tool) {
                    self.shape(a, self.last);
                }
            }
            _ => return false,
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}

// --- the system monitor --------------------------------------------------------------------
struct Monitor {
    next: Instant,
    cpu: Vec<i32>,
    net: Vec<i64>,
    mem: (i64, i64),
    before: (u64, u64, i64, Instant),
    ticks: HashMap<u32, u64>,
    busy: Vec<(String, i32, i64)>,
    info: String,
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

impl Monitor {
    fn new() -> Monitor {
        let cpuinfo = read("/proc/cpuinfo");
        let name = cpuinfo.lines().find(|l| l.starts_with("model name") || l.starts_with("Model")).and_then(|l| l.split_once(':')).map_or("", |v| v.1).trim();
        let info = format!("{}   Linux {}", name.split_whitespace().collect::<Vec<_>>().join(" "), read("/proc/sys/kernel/osrelease").trim());
        let mut m = Monitor { next: Instant::now(), cpu: vec![], net: vec![], mem: (0, 1), before: (0, 0, 0, Instant::now()), ticks: HashMap::new(), busy: vec![], info: info.trim().into() };
        m.measure();
        m.cpu.clear();
        m.net.clear();
        m
    }

    fn measure(&mut self) {
        let stat = read("/proc/stat");
        let v: Vec<u64> = stat.lines().next().unwrap_or("").split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
        let (all, idle) = (v.iter().take(8).sum::<u64>(), v.get(3).unwrap_or(&0) + v.get(4).unwrap_or(&0));
        let spent = all.saturating_sub(self.before.0).max(1);
        self.cpu.push((100 * (spent - idle.saturating_sub(self.before.1).min(spent)) / spent) as i32);
        let bytes: i64 = read("/proc/net/dev").lines().skip(2).filter(|l| !l.trim_start().starts_with("lo:")).filter_map(|l| l.split_once(':')).map(|(_, v)| {
            let n: Vec<i64> = v.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            n.first().unwrap_or(&0) + n.get(8).unwrap_or(&0)
        }).sum();
        let ms = self.before.3.elapsed().as_millis().max(1) as i64;
        self.net.push((bytes - self.before.2).max(0) * 1000 / ms);
        for g in [self.cpu.len(), self.net.len()] {
            if g > 240 {
                self.cpu.remove(0);
                self.net.remove(0);
                break;
            }
        }
        let mi = read("/proc/meminfo");
        let kb = |k: &str| mi.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|n| n.parse::<i64>().ok()).unwrap_or(0);
        self.mem = (kb("MemTotal:") - kb("MemAvailable:"), kb("MemTotal:").max(1));
        // the programs that did the most since the last time
        let mut now = HashMap::new();
        self.busy.clear();
        for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            let s = read(&format!("/proc/{}/stat", pid));
            let (Some(a), Some(b)) = (s.find('('), s.rfind(')')) else { continue };
            let f: Vec<&str> = s[b + 1..].split_whitespace().collect();
            let n = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            let t = n(11) + n(12);
            now.insert(pid, t);
            let did = t.saturating_sub(*self.ticks.get(&pid).unwrap_or(&t));
            self.busy.push((s[a + 1..b].to_string(), (did * 100 / spent) as i32, n(21) as i64 * 4));
        }
        self.ticks = now;
        self.busy.sort_by_key(|b| (-b.1, -b.2));
        self.busy.truncate(30);
        self.before = (all, idle, bytes, Instant::now());
    }
}

fn graph(c: &mut Canvas, r: Rect, v: &[i64], top: i64, l: &Look) {
    well(c, r, l);
    let i = r.inset(3);
    for k in 1..4 {
        for x in (i.x..i.right()).step_by(6) {
            c.fill(Rect::new(x, i.y + i.h * k / 4, 2, 1), mix(l.well, l.dim, 100));
        }
    }
    let n = (i.w / 4) as usize;
    let part = &v[v.len().saturating_sub(n)..];
    for (k, x) in part.iter().enumerate() {
        let h = ((*x * i.h as i64 / top.max(1)) as i32).clamp(1, i.h);
        let px = i.right() - (part.len() - k) as i32 * 4;
        c.fill(Rect::new(px, i.bottom() - h, 3, h), mix(l.accent, l.well, 90));
        c.fill(Rect::new(px, i.bottom() - h, 3, 2.min(h)), l.accent);
    }
}

impl Native for Monitor {
    fn title(&self) -> String {
        "System Monitor".into()
    }
    fn size(&self) -> (i32, i32) {
        (520, 420)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let half = (r.w - 30) / 2;
        let gh = ((r.h - 130) / 2).clamp(40, 130);
        let y = r.y + 8;
        c.text(r.x + 10, y, &format!("Processor   {}%", self.cpu.last().unwrap_or(&0)), l.text);
        graph(c, Rect::new(r.x + 10, y + 19, half, gh), &self.cpu.iter().map(|v| *v as i64).collect::<Vec<_>>(), 100, l);
        let speed = *self.net.last().unwrap_or(&0);
        c.text(r.x + 20 + half, y, &format!("Network   {} / s", size_text(speed as u64)), l.text);
        graph(c, Rect::new(r.x + 20 + half, y + 19, half, gh), &self.net, self.net.iter().copied().max().unwrap_or(1).max(20_000), l);
        let y = y + gh + 28;
        c.text(r.x + 10, y, &format!("Memory   {} of {}", size_text(self.mem.0 as u64 * 1024), size_text(self.mem.1 as u64 * 1024)), l.text);
        meter(c, Rect::new(r.x + 10, y + 19, r.w - 20, 18), (self.mem.0 / 1024) as i32, (self.mem.1 / 1024) as i32, l);
        let y = y + 44;
        let v = Rect::new(r.x + 10, y, r.w - 20, r.bottom() - y - 26);
        well(c, v, l);
        for (i, (name, cpu, kb)) in self.busy.iter().enumerate() {
            let ly = v.y + 6 + i as i32 * 16;
            if ly + 16 > v.bottom() {
                break;
            }
            crate::words::raw(|| c.text_fit(v.x + 8, ly, v.w - 190, name, l.text));
            let t = format!("{}%", cpu);
            c.text(v.right() - 120 - text_width(&t), ly, &t, if *cpu > 20 { l.accent } else { l.dim });
            let t = size_text(*kb as u64 * 1024);
            c.text(v.right() - 12 - text_width(&t), ly, &t, l.dim);
        }
        c.text_fit(r.x + 10, r.bottom() - 21, r.w - 20, &self.info, l.dim);
    }
    fn key(&mut self, _: &Key) -> bool {
        false
    }
    fn mouse(&mut self, _: Mouse, _: i32, _: i32, _: Rect) -> bool {
        false
    }
    fn tick(&mut self) -> bool {
        if Instant::now() < self.next {
            return false;
        }
        self.next = Instant::now() + Duration::from_millis(1500);
        self.measure();
        true
    }
}

// --- Looks ----------------------------------------------------------------------------------
struct Looks {
    tab: usize,
    s: HashMap<&'static str, String>,
    /// Small wallpapers, painted when they come into sight; and for which look.
    thumbs: Vec<Option<Canvas>>,
    thumbs_for: String,
    /// How far down the wallpapers are.
    top: i32,
    asks: Vec<Ask>,
    drag: bool,
    /// The small one in the window.
    saver: Option<Saver>,
}

/// A row of choices: the setting, what it says, and each value with its name.
type Choice = (&'static str, &'static str, &'static [(&'static str, &'static str)]);
const CHOICES: [Choice; 8] = [
    ("dock", "Dock", &[("left", "Left"), ("top", "Top"), ("right", "Right"), ("bottom", "Bottom")]),
    ("corners", "Corners", &[("0", "Square"), ("2", "Small"), ("6", "Soft"), ("10", "Round"), ("14", "Rounder")]),
    ("pointer", "Pointer size", &[("1", "Small"), ("2", "Medium"), ("3", "Large"), ("4", "Larger"), ("5", "Huge")]),
    ("speed", "Pointer speed", &[("0", "Slow"), ("1", "Normal"), ("2", "Fast"), ("3", "Faster")]),
    ("scale", "Size of the pixels", &[("0", "Auto"), ("1", "1 x"), ("2", "2 x"), ("3", "3 x")]),
    ("night", "Night light", &[("0", "Off"), ("evening", "Evenings"), ("1", "On")]),
    ("desk_icons", "Desktop icons", &[("1", "Show"), ("0", "Hide")]),
    ("cat", "Desktop pet", &[("0", "No"), ("1", "Yes!")]),
];
const TABS: [&str; 4] = ["Colours", "Wallpaper", "Desktop", "Screen saver"];
const DETAILS: [(&str, &str); 2] = [("pixels", "Pixels"), ("fine", "Full resolution")];
const MODES: [(&str, &str); 3] = [("", "As it is"), ("light", "Light"), ("dark", "Dark")];
const MINUTES: [&str; 6] = ["1", "2", "5", "10", "15", "30"];
const FIELD: Rect = Rect { x: 16, y: 332, w: 608, h: 96 };

impl Looks {
    fn new(s: &Settings) -> Looks {
        let names = [("look", "dusk"), ("mode", ""), ("accent", ""), ("wallpaper", "hills"), ("picture", ""), ("dock", "left"), ("corners", "6"), ("pointer", "1"), ("speed", "1"), ("scale", "0"), ("detail", "pixels"), ("night", "0"), ("desk_icons", "1"), ("cat", "0"), ("saver", ""), ("saver_minutes", ""), ("saver_lock", "")];
        let mut v: HashMap<&'static str, String> = names.into_iter().map(|(k, d)| (k, s.get(k, d))).collect();
        // (until something is chosen here, what Kilobyte's settings say counts)
        for (k, old, usual) in [("saver", "saver-mode", "random"), ("saver_minutes", "saver-minutes", "5")] {
            if v[k].is_empty() {
                v.insert(k, kilobyte_setting(old).filter(|v| !v.is_empty()).unwrap_or(usual.into()));
            }
        }
        if v["saver_lock"].is_empty() {
            v.insert("saver_lock", if kilobyte_setting("saver-lock").is_some() { "1" } else { "0" }.into());
        }
        let mut l = Looks { tab: 0, s: v, thumbs: vec![], thumbs_for: String::new(), top: 0, asks: vec![], drag: false, saver: None };
        // (the one that is chosen is in sight)
        let at = WALLPAPERS.iter().position(|w| w.0 == l.s["wallpaper"]).unwrap_or(0) as i32 / 6 * 88;
        l.scroll(at - 88);
        l
    }
    fn set(&mut self, k: &'static str, v: String) {
        if self.s[k] != v {
            self.s.insert(k, v.clone());
            self.asks.push(Ask::Set(k, v));
        }
    }
    fn tab(i: i32) -> Rect {
        Rect::new(16 + i * 153, 12, 149, 28)
    }
    fn swatch(i: i32) -> Rect {
        Rect::new(16 + i % 6 * 102, 82 + i / 6 * 74, 96, 66)
    }
    fn accent(i: i32) -> Rect {
        if i == 0 { Rect::new(16, 260, 130, 28) } else { Rect::new(156 + (i - 1) * 38, 260, 32, 28) }
    }
    fn mode(i: i32) -> Rect {
        Rect::new(308 + i * 106, 52, 102, 25)
    }
    /// Where the wallpapers are, and each of them in it.
    const GRID: Rect = Rect::new(10, 52, 622, 354);
    fn thumb(&self, i: i32) -> Rect {
        Rect::new(16 + i % 6 * 102, 57 + i / 6 * 88 - self.top, 96, 62)
    }
    fn high() -> i32 {
        (WALLPAPERS.len() as i32 + 5) / 6 * 88 + 6
    }
    fn scroll(&mut self, to: i32) {
        self.top = to.clamp(0, (Looks::high() - Looks::GRID.h).max(0));
    }
    fn detail(i: i32) -> Rect {
        Rect::new(150 + i * 152, 416, 146, 28)
    }
    fn saver(i: i32) -> Rect {
        Rect::new(16 + i / 14 * 130, 56 + i % 14 * 29, 126, 26)
    }
    fn minute(i: i32) -> Rect {
        Rect::new(292 + i * 56, 330, 52, 28)
    }
    const LOCK: Rect = Rect::new(292, 368, 200, 30);
    const START: Rect = Rect::new(498, 368, 126, 30);
    fn screen() -> Rect {
        Rect::new(298, 62, 320, 200)
    }
    fn choice(row: i32, i: i32) -> Rect {
        Rect::new(170 + i * 92, 60 + row * 50, 88, 30)
    }
    fn pick(&mut self, x: i32, y: i32) {
        let (x, y) = ((x - FIELD.x).clamp(0, FIELD.w - 1) / 16, (y - FIELD.y).clamp(0, FIELD.h - 1) / 16);
        self.set("accent", format!("{:06x}", crate::look::field_colour(x, FIELD.w / 16, y, FIELD.h / 16)));
    }
}

impl Native for Looks {
    fn title(&self) -> String {
        "Looks".into()
    }
    fn size(&self) -> (i32, i32) {
        (640, 480)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        for (i, t) in TABS.iter().enumerate() {
            button(c, Looks::tab(i as i32).shift(r.x, r.y), t, l, i == self.tab);
        }
        c.fill(Rect::new(r.x + 16, r.y + 47, r.w - 32, 1), mix(l.panel, l.dim, 90));
        match self.tab {
            0 => {
                c.text(r.x + 16, r.y + 57, "Colours", l.text);
                for (i, (id, name)) in MODES.iter().enumerate() {
                    button(c, Looks::mode(i as i32).shift(r.x, r.y), name, l, *id == self.s["mode"]);
                }
                for (i, k) in LOOKS.iter().enumerate() {
                    let k = &crate::look::shown(k, &self.s["mode"]);
                    let q = Looks::swatch(i as i32).shift(r.x, r.y);
                    c.chip(q, if k.id == self.s["look"] { l.accent } else { l.line });
                    let k2 = c.corners(q, corner(q));
                    let q = q.inset(3);
                    c.fill(q, k.sky[2]);
                    c.fill(Rect::new(q.x, q.y + 20, q.w, 14), k.sky[3]);
                    let w = Rect::new(q.x + 8, q.y + 8, 50, 30);
                    c.fill(w, k.line);
                    c.fill(w.inset(1), k.panel);
                    c.fill(Rect::new(w.x + 1, w.y + 1, w.w - 2, 8), k.accent);
                    c.fill(Rect::new(w.x + 6, w.y + 14, 30, 2), k.text);
                    c.fill(Rect::new(w.x + 6, w.y + 19, 38, 2), k.dim);
                    c.fill(Rect::new(q.x, q.bottom() - 17, q.w, 17), k.panel);
                    c.text_center(Rect::new(q.x, q.bottom() - 17, q.w, 17), k.name, k.text);
                    c.cut(&k2, if k.id == self.s["look"] { l.accent } else { l.line });
                }
                c.text(r.x + 16, r.y + 238, "Accent colour", l.text);
                button(c, Looks::accent(0).shift(r.x, r.y), "From the look", l, self.s["accent"].is_empty());
                for (i, a) in ACCENTS.iter().enumerate() {
                    let q = Looks::accent(i as i32 + 1).shift(r.x, r.y);
                    let on = self.s["accent"] == format!("{:06x}", a);
                    c.chip(q, if on { l.text } else { l.line });
                    c.chip_in(q, if on { 3 } else { 2 }, *a);
                }
                c.text(r.x + 16, r.y + 306, "Any other", l.dim);
                let hex = format!("#{:06x}", l.accent);
                c.text(r.x + FIELD.right() - text_width(&hex) - 26, r.y + 306, &hex, l.dim);
                let q = Rect::new(r.x + FIELD.right() - 18, r.y + 304, 18, 18);
                c.chip(q, l.line);
                c.chip_in(q, 2, l.accent);
                let f = FIELD.shift(r.x, r.y);
                let on = f.inset(-2);
                c.chip(on, l.line);
                for y in 0..FIELD.h / 16 {
                    for x in 0..FIELD.w / 16 {
                        let col = crate::look::field_colour(x, FIELD.w / 16, y, FIELD.h / 16);
                        let q = Rect::new(f.x + x * 16, f.y + y * 16, 16, 16);
                        c.fill(q, col);
                        if col == l.accent {
                            c.frame(q, 2, 0xffffff);
                            c.frame(q.inset(2), 1, 0);
                        }
                    }
                }
            }
            1 => {
                let kind = format!("{:x}{:x}{}", l.accent, l.panel, self.s["detail"]);
                if self.thumbs_for != kind {
                    self.thumbs = vec![None; WALLPAPERS.len()];
                    self.thumbs_for = kind;
                }
                let fine = self.s["detail"] == "fine";
                let view = Looks::GRID.shift(r.x, r.y);
                let old = c.push_clip(view);
                for (i, (id, name)) in WALLPAPERS.iter().enumerate() {
                    let q = self.thumb(i as i32).shift(r.x, r.y);
                    if !Rect::new(q.x, q.y, q.w, 82).hits(view) {
                        continue;
                    }
                    let small = self.thumbs[i].get_or_insert_with(|| if fine { crate::fine::paint(id, l, 180, 112) } else { None }.unwrap_or_else(|| wallpaper(id, l, 180, 112)));
                    let on = *id == self.s["wallpaper"];
                    let ring = if on { l.accent } else { l.line };
                    c.chip(q, ring);
                    let k = c.corners(q, corner(q));
                    c.stretch(&small.px, 180, 112, q.inset(3));
                    c.cut(&k, ring);
                    crate::words::raw(|| c.text_center(Rect::new(q.x - 3, q.bottom() + 3, q.w + 6, 16), &fit(name, q.w + 4), if on { l.accent } else { l.text }));
                }
                c.set_clip(old);
                scroll_mark(c, Rect::new(view.right() - 6, view.y + 4, 6, view.h - 8), self.top, view.h, Looks::high(), l);
                c.text(r.x + 16, r.y + 422, "The picture is in", l.text);
                for (i, (id, name)) in DETAILS.iter().enumerate() {
                    button(c, Looks::detail(i as i32).shift(r.x, r.y), name, l, *id == self.s["detail"]);
                }
                let t = if self.s["wallpaper"] == "picture" { format!("Your picture: {}", self.s["picture"]) } else { "Your own: open a picture and press \"As wallpaper\".".into() };
                c.text_fit(r.x + 16, r.y + 454, r.w - 32, &t, l.dim);
            }
            3 => {
                for (i, (id, name)) in SAVERS.iter().chain(&[("off", "None")]).enumerate() {
                    button(c, Looks::saver(i as i32).shift(r.x, r.y), name, l, *id == self.s["saver"]);
                }
                let q = Looks::screen().shift(r.x, r.y);
                c.chip(q.inset(-6), l.line);
                c.fill(Rect::new(q.x + 130, q.bottom() + 6, 60, 8), l.line);
                c.fill(Rect::new(q.x + 96, q.bottom() + 13, 128, 5), l.line);
                match &mut self.saver {
                    _ if self.s["saver"] == "off" => c.fill(q, 0x0a0a10),
                    Some(s) => s.draw(c, q),
                    none => none.insert(Saver::new(&self.s["saver"], l)).draw(c, q),
                }
                c.text(r.x + 292, r.y + 306, "Minutes until it starts", l.text);
                for (i, m) in MINUTES.iter().enumerate() {
                    button(c, Looks::minute(i as i32).shift(r.x, r.y), m, l, *m == self.s["saver_minutes"]);
                }
                button(c, Looks::LOCK.shift(r.x, r.y), "Then ask for the password", l, self.s["saver_lock"] == "1");
                button(c, Looks::START.shift(r.x, r.y), "Show it now", l, false);
                c.text_fit(r.x + 292, r.y + 416, r.w - 306, "Not while a film or music plays.", l.dim);
            }
            _ => {
                for (row, (k, label, v)) in CHOICES.iter().enumerate() {
                    c.text(r.x + 16, r.y + 67 + 50 * row as i32, label, l.text);
                    for (i, (id, name)) in v.iter().enumerate() {
                        button(c, Looks::choice(row as i32, i as i32).shift(r.x, r.y), name, l, *id == self.s[k]);
                    }
                }
            }
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Up if self.tab == 1 => self.scroll(self.top - 88),
            Sym::Down if self.tab == 1 => self.scroll(self.top + 88),
            Sym::PageUp if self.tab == 1 => self.scroll(self.top - 264),
            Sym::PageDown if self.tab == 1 => self.scroll(self.top + 264),
            Sym::Tab | Sym::Right => self.tab = (self.tab + 1) % TABS.len(),
            Sym::Left => self.tab = (self.tab + TABS.len() - 1) % TABS.len(),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        match m {
            Mouse::Wheel(n) if self.tab == 1 => self.scroll(self.top + n * 14),
            Mouse::Up(_) => self.drag = false,
            Mouse::Move if self.drag => self.pick(x, y),
            Mouse::Down(1) | Mouse::Double => {
                if let Some(i) = (0..TABS.len() as i32).find(|i| Looks::tab(*i).contains(x, y)) {
                    self.tab = i as usize;
                    return true;
                }
                match self.tab {
                    0 => {
                        if let Some(i) = (0..MODES.len()).find(|i| Looks::mode(*i as i32).contains(x, y)) {
                            self.set("mode", MODES[i].0.into());
                        }
                        if let Some(i) = (0..LOOKS.len()).find(|i| Looks::swatch(*i as i32).contains(x, y)) {
                            self.set("look", LOOKS[i].id.into());
                        }
                        match (0..=ACCENTS.len()).find(|i| Looks::accent(*i as i32).contains(x, y)) {
                            Some(0) => self.set("accent", String::new()),
                            Some(i) => self.set("accent", format!("{:06x}", ACCENTS[i - 1])),
                            None => {}
                        }
                        if FIELD.contains(x, y) {
                            self.drag = true;
                            self.pick(x, y);
                        }
                    }
                    1 => {
                        let i = (0..WALLPAPERS.len()).filter(|_| Looks::GRID.contains(x, y)).find(|i| self.thumb(*i as i32).contains(x, y));
                        if let Some(i) = i {
                            self.set("wallpaper", WALLPAPERS[i].0.into());
                        }
                        if let Some(i) = (0..DETAILS.len()).find(|i| Looks::detail(*i as i32).contains(x, y)) {
                            self.set("detail", DETAILS[i].0.into());
                        }
                    }
                    3 => {
                        if let Some(i) = (0..=SAVERS.len()).find(|i| Looks::saver(*i as i32).contains(x, y)) {
                            self.set("saver", SAVERS.get(i).map_or("off", |s| s.0).into());
                            self.saver = None;
                        }
                        if let Some(i) = (0..MINUTES.len()).find(|i| Looks::minute(*i as i32).contains(x, y)) {
                            self.set("saver_minutes", MINUTES[i].into());
                        }
                        if Looks::LOCK.contains(x, y) {
                            self.set("saver_lock", if self.s["saver_lock"] == "1" { "0" } else { "1" }.into());
                        }
                        if Looks::START.contains(x, y) && self.s["saver"] != "off" {
                            self.asks.push(Ask::Saver(self.s["saver"].clone()));
                        }
                    }
                    _ => {
                        for (row, (k, _, v)) in CHOICES.iter().enumerate() {
                            if let Some(i) = (0..v.len()).find(|i| Looks::choice(row as i32, *i as i32).contains(x, y)) {
                                self.set(k, v[i].0.into());
                            }
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        self.tab == 3 && self.s["saver"] != "off" && self.saver.as_mut().is_some_and(|s| s.tick())
    }
    fn lively(&self) -> bool {
        self.tab == 3
    }
    fn open(&mut self, p: &Path) -> bool {
        if let Some(i) = TABS.iter().position(|t| Path::new(t) == p) {
            self.tab = i;
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}

// --- About -----------------------------------------------------------------------------------
/// About this computer: Megabyte, its version and channel, what the computer is.
struct About {
    /// What is shown: name and value.
    facts: Vec<(&'static str, String)>,
    version: String,
    asks: Vec<Ask>,
    button: Rect,
}

impl About {
    fn new() -> About {
        let read = |p: &str| std::fs::read_to_string(p).map(|t| t.trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string()).ok().filter(|t| !t.is_empty());
        let model = read("/proc/device-tree/model").or_else(|| {
            let (v, n) = (read("/sys/class/dmi/id/sys_vendor").unwrap_or_default(), read("/sys/class/dmi/id/product_name")?);
            Some(if n.starts_with(&v) || v.is_empty() || v.contains("To be filled") { n } else { format!("{} {}", v, n) })
        });
        let cpu = std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("model name").map(|v| v.trim_start_matches([' ', '\t', ':']).split_whitespace().collect::<Vec<_>>().join(" "))));
        // (Macs with Apple's chips say which in the device tree)
        let cpu = cpu.or_else(|| {
            let c = read("/proc/device-tree/compatible")?;
            let chip = c.split('\0').find_map(|x| x.strip_prefix("apple,t"))?;
            Some(match chip { "8103" => "Apple M1", "8112" => "Apple M2", "6000" => "Apple M1 Pro", "6001" => "Apple M1 Max", "6002" => "Apple M1 Ultra", "6020" => "Apple M2 Pro", "6021" => "Apple M2 Max", "6022" => "Apple M2 Ultra", _ => "Apple silicon" }.to_string())
        });
        let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
        let mem = std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("MemTotal:").and_then(|v| v.trim().trim_end_matches(" kB").parse::<u64>().ok())));
        let mut facts = vec![];
        if let Some(m) = model {
            facts.push(("Computer", m));
        }
        if let Some(c) = cpu {
            facts.push(("Processor", if cores > 0 { format!("{}, {} cores", c, cores) } else { c }));
        }
        if let Some(m) = mem {
            facts.push(("Memory", format!("{} GB", (m as f64 / 1048576.0).round().max(1.0))));
        }
        if let Some(f) = sys::room(Path::new("/")) {
            facts.push(("Disk", format!("{} free", size_text(f))));
        }
        if let Some(h) = read("/etc/hostname") {
            facts.push(("Name", h));
        }
        let channel = if read("/etc/kilobyte/channel").as_deref() == Some("test") { "test versions" } else { "the usual updates" };
        let commit = read("/usr/share/kilobyte/commit").map(|c| c.chars().take(7).collect::<String>()).filter(|c| c != "unknown");
        let version = format!("Version {}{} · {}", env!("CARGO_PKG_VERSION"), commit.map_or(String::new(), |c| format!(" ({})", c)), channel);
        About { facts, version, asks: vec![], button: Rect::default() }
    }
}

impl Native for About {
    fn title(&self) -> String {
        "About Megabyte".into()
    }
    fn size(&self) -> (i32, i32) {
        (500, 190 + 22 * self.facts.len() as i32 + 60)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        // the sign and the name, on a band of the accent colour
        let band = Rect::new(r.x, r.y, r.w, 112);
        c.fill(band, mix(l.panel, l.accent, 30));
        icons::logo(c, r.x + 28, r.y + 26, 10, crate::look::sign(l));
        c.text_big(r.x + 116, r.y + 26, "Megabyte", l.text, 3);
        c.text_fit(r.x + 118, r.y + 78, r.w - 130, &self.version, l.dim);
        let mut y = band.bottom() + 20;
        for (k, v) in &self.facts {
            c.text(r.x + 28, y, k, l.dim);
            c.text_fit(r.x + 128, y, r.w - 150, v, l.text);
            y += 22;
        }
        self.button = Rect::new(r.x + 28, y + 10, 170, 30);
        button(c, self.button, "Check for updates", l, false);
        let credit = "Free software (GNU GPL 3 or later), made with Debian and Kilobyte. Its design follows DiomedesOS Shell.";
        for (i, line) in wrap(credit, r.w - 56).iter().take(2).enumerate() {
            c.text(r.x + 28, r.bottom() - 44 + 17 * i as i32, line, mix(l.dim, l.panel, 60));
        }
        // (the button is found from the inside's top left)
        self.button = Rect::new(self.button.x - r.x, self.button.y - r.y, self.button.w, self.button.h);
    }
    fn key(&mut self, _: &Key) -> bool {
        false
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        if m == Mouse::Down(1) && self.button.contains(x, y) {
            self.asks.push(Ask::Start("Settings:Update".into()));
        }
        false
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::SHIFT;

    #[test]
    fn files_can_be_made_named_and_opened() {
        let d = std::env::temp_dir().join(format!("mb-files-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Zebra")).unwrap();
        std::fs::write(d.join("a.txt"), "hello").unwrap();
        std::fs::write(d.join(".secret"), "").unwrap();
        let mut f = Files::new(d.clone());
        assert_eq!(f.list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Zebra", "a.txt"]);
        let key = |f: &mut Files, s: &str| f.key(&Key::parse(s).unwrap());
        key(&mut f, "f7");
        for k in ["n", "e", "w", "enter"] {
            key(&mut f, k);
        }
        assert!(d.join("new").is_dir());
        key(&mut f, "a");
        key(&mut f, "f2");
        for _ in 0..5 {
            key(&mut f, "backspace");
        }
        for k in ["b", ".", "m", "d", "enter"] {
            key(&mut f, k);
        }
        assert!(d.join("b.md").is_file() && !d.join("a.txt").exists());
        key(&mut f, "enter");
        assert_eq!(f.asks(), [Ask::Open(d.join("b.md"), false)]);
        // a name that is taken does not overwrite
        key(&mut f, "f2");
        for _ in 0..4 {
            key(&mut f, "backspace");
        }
        for k in ["n", "e", "w", "enter"] {
            key(&mut f, k);
        }
        assert!(d.join("b.md").is_file());
        assert!(matches!(f.asks()[..], [Ask::Note(..)]));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn long_names_take_two_lines() {
        let v = name_lines("A rather long name of a file.txt", 80);
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|t| text_width(t) <= 80), "{:?}", v);
    }

    #[test]
    fn paint_draws_and_takes_back() {
        let mut p = Paint::new();
        let r = Rect::new(0, 0, 488, 458);
        let (fx, fy, n) = p.field(r);
        let at = |x: i32, y: i32| (fx + x * n + 1, fy + y * n + 1);
        let (a, b) = (at(2, 2), at(9, 2));
        p.mouse(Mouse::Down(1), a.0, a.1, r);
        p.mouse(Mouse::Move, b.0, b.1, r);
        p.mouse(Mouse::Up(1), b.0, b.1, r);
        assert_eq!(p.px.iter().filter(|c| **c != EMPTY).count(), 8);
        p.key(&Key::parse("f").unwrap());
        let c = at(20, 20);
        p.mouse(Mouse::Down(1), c.0, c.1, r);
        assert!(p.px.iter().all(|c| *c != EMPTY));
        p.act(1);
        p.act(1);
        assert!(p.px.iter().all(|c| *c == EMPTY));
    }

    #[test]
    fn pictures_from_ffmpeg() {
        let (w, h, px) = ppm(b"P6\n2 1\n255\n\x01\x02\x03\x0a\x20\x0a").unwrap();
        assert_eq!((w, h, px), (2, 1, vec![0x010203, 0x0a200a]));
        assert!(ppm(b"P6\n9 9\n255\nabc").is_none() && ppm(b"").is_none());
    }

    #[test]
    fn all_of_them_draw_at_any_size() {
        for line in TABLE.lines() {
            let id = line.split('|').next().unwrap();
            // (the Terminal is a window of text: desk.rs, open_terminal)
            if id == "mb:terminal" {
                continue;
            }
            let mut n = make(id, None, &Settings::load()).unwrap();
            for (w, h) in [n.size(), (120, 60), (1, 1), (1500, 900)] {
                let mut c = Canvas::new(w, h);
                n.draw(&mut c, Rect::new(0, 0, w, h), &LOOKS[0]);
                for m in [Mouse::Down(1), Mouse::Move, Mouse::Up(1), Mouse::Wheel(3)] {
                    n.mouse(m, w / 2, h / 2, Rect::new(0, 0, w, h));
                }
            }
            n.key(&Key { sym: Sym::Down, mods: SHIFT, repeat: false });
            n.tick();
        }
    }
}

/// (HOME is one for the whole process: a test that needs it has it alone, and empty.)
#[cfg(test)]
pub fn tests_home() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let home = std::env::temp_dir().join(format!("mb-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("Desktop/Folder")).unwrap();
    std::env::set_var("HOME", &home);
    std::env::remove_var("XDG_CONFIG_HOME");
    one
}
