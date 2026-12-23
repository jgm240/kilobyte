//! For people who are new here: the first look around, answers to "How do
//! I…?", Settings with pictures, programs to get, notes that stick to the
//! desktop, and a cat.
use crate::edit::{Area, Field};
use crate::gfx::{corner, fit, luma, mix, text_width, wrap, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym};
use crate::look::{home, wallpaper, Look, Settings, LOOKS};
use crate::natives::{button, scroll_mark, well, Ask, Mouse, Native};
use crate::sys;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const LIB: &str = "/usr/lib/kilobyte";

/// What people want to do, for the first page of Programs: program, words, more.
pub const TASKS: [(&str, &str, &str); 14] = [
    ("mb:browser", "Go on the Internet", "Web pages, videos and web mail"),
    ("mb:mail", "Write an email", "Read and answer your mail"),
    ("mb:edit", "Write something", "A letter, a list, an idea"),
    ("mb:files", "Open my files", "Documents, downloads, pictures"),
    ("mb:view", "Look at pictures", "Photos in your Pictures folder"),
    ("mb:music", "Listen to music", "Songs in your Music folder"),
    ("Video", "Watch a video", "Films in your Videos folder"),
    ("mb:solitaire", "Play a game", "Solitaire; more under Games"),
    ("mb:paint", "Draw a picture", "With large, friendly pixels"),
    ("mb:calc", "Work something out", "The calculator"),
    ("mb:shop", "Get more programs", "Office, photos, learning, games"),
    ("mb:looks", "Make it look nice", "Colours, wallpaper, screen saver"),
    ("mb:settings", "Change a setting", "Wi-Fi, printer, users and more"),
    ("mb:help", "Get help", "How do I…?"),
];

/// Other words people look for, for the search in Programs.
pub fn words(id: &str) -> &'static str {
    match id {
        "mb:browser" => "internet online surf website www google search firefox videos",
        "mb:web" => "internet website surf",
        "mb:mail" => "mail post letter message inbox",
        "mb:edit" => "write letter document text word type",
        "mb:files" => "folder document download explorer finder",
        "mb:view" => "photo image foto album",
        "mb:music" => "song mp3 audio play album",
        "Video" => "film movie watch play mp4 dvd",
        "YouTube" => "film movie watch clip",
        "mb:paint" => "draw picture art colour",
        "mb:calc" => "sum plus count maths number",
        "mb:sheet" => "table budget list excel numbers",
        "mb:shop" => "install download app application software store more",
        "mb:looks" => "theme colour color background wallpaper design pointer cursor dark screensaver",
        "mb:settings" => "control panel options configure preferences wifi",
        "mb:help" => "manual how question problem support",
        "mb:monitor" => "task manager slow busy memory hang",
        "mb:sticky" => "remember memo reminder post",
        "Trash" => "delete deleted recycle bin restore undo",
        "USB" => "stick flash drive memory card pendrive",
        "Print" => "printer paper",
        "Backup" => "copy save safe restore",
        "Shutdown" => "off quit exit power turn",
        "Users" => "account child family login",
        _ => "",
    }
}

pub struct Topic {
    pub title: &'static str,
    words: &'static str,
    text: &'static str,
    /// Buttons: what they say and what they start.
    go: &'static [(&'static str, &'static str)],
}
const fn topic(title: &'static str, words: &'static str, text: &'static str, go: &'static [(&'static str, &'static str)]) -> Topic {
    Topic { title, words, text, go }
}

pub const TOPICS: [Topic; 31] = [
    topic("Find my way around", "start begin desktop dock programs new first", "The strip at the side of the screen is the dock. The M at its start opens Programs: everything this computer can do. Below it are the programs you use most; one click starts them.\n\nPress the key with the logo (between Ctrl and Alt) to open Programs, then just type what you want: \"music\", \"letter\", \"wifi\".\n\nRight-click almost anything to see what you can do with it.", &[("Open the first look around", "mb:welcome")]),
    topic("Go on the Internet", "web browser online website surf", "Open the Browser (the globe in the dock) and type an address or what you are looking for at the top.\n\nIf pages do not load, the computer may not be connected: look at the small bars near the clock.", &[("Open the Browser", "mb:browser"), ("Wi-Fi settings", "Settings:Wi-Fi")]),
    topic("Connect to Wi-Fi", "wifi wireless network internet password router", "Open the Wi-Fi settings, switch Wi-Fi on, choose the name of your network and type its password. It is often printed on the back of your router.\n\nThe computer remembers it and connects by itself next time. With a network cable there is nothing to set up.", &[("Wi-Fi settings", "Settings:Wi-Fi")]),
    topic("Write a letter", "document text type editor word", "Open the Editor and type. Save it with the Save button or Ctrl+S, and give it a name you will know again, such as \"letter to Anna\".\n\nFor letters with pictures and different fonts, get an office program from Get Programs.", &[("Open the Editor", "mb:edit"), ("Get Programs", "mb:shop")]),
    topic("Find a file again", "search lost where document saved", "Press Ctrl+Space and type a part of its name, or a word that is in it.\n\nWhat you worked on lately is also in Programs, under Recent files.", &[("Open Find", "mb:find")]),
    topic("Get back something I threw away", "delete deleted trash undo restore recycle", "Nothing is gone at once. Right after throwing something away, a note offers \"Put back\".\n\nLater, open the Trash on the desktop, choose it and put it back where it was. Only emptying the trash deletes things for good.", &[("Open the Trash", "Trash")]),
    topic("Look at my photos", "picture image camera album", "Put them into the folder Pictures. The Picture Viewer shows them one after another with the arrow keys, and \"As wallpaper\" puts one on your desktop.", &[("Open the Picture Viewer", "mb:view"), ("Open Files", "mb:files")]),
    topic("Listen to music", "song mp3 cd audio", "Put your songs into the folder Music, then open Music and click one. The keys for louder and quieter work everywhere.", &[("Open Music", "mb:music")]),
    topic("Watch a video", "film movie dvd youtube", "Films in the folder Videos open in the Video Player. Videos on the web play in the Browser. DVDs open in the Disc Player.", &[("Video Player", "Video"), ("Browser", "mb:browser")]),
    topic("Send an email", "mail post message account", "If you read your mail on a web page, open it in the Browser as usual.\n\nTo have it in a program of its own, open Email. The first time it asks for your address and password. Some mail providers want an \"app password\" that you make on their web page.", &[("Open Email", "mb:mail"), ("Browser", "mb:browser")]),
    topic("Print something", "printer paper page", "Switch the printer on and add it once under Printers. Most printers on your network or on a USB cable are found by themselves.\n\nThen choose Print, or in the Browser press Ctrl+P.", &[("Printers", "Settings:Printers"), ("Print a file", "Print")]),
    topic("Use a USB stick", "flash drive memory card copy eject", "Plug it in: a note appears; click \"Open\" in it. Your stick is then in Files, on the left.\n\nBefore you pull it out, choose \"Safely remove\" in USB sticks, so that everything is really written to it.", &[("USB sticks", "USB"), ("Open Files", "mb:files")]),
    topic("Copy and paste", "clipboard ctrl cut move text", "Mark text by dragging the mouse over it. Ctrl+C copies it, Ctrl+V puts it where you are typing, Ctrl+X takes it away and remembers it.\n\nThe same works for files in Files. In the Terminal it is Ctrl+Shift+C and Ctrl+Shift+V.", &[]),
    topic("Move windows and make them larger", "window resize maximise full screen side", "Drag a window by its title. Pull at an edge or a corner to change its size.\n\nThe buttons at its top right: the line puts it away, the square makes it as large as the screen (and back), the cross closes it.\n\nDrag it to the left or right edge of the screen and it fills that half: good for looking at two things at once.", &[]),
    topic("Find a window that is gone", "lost hidden minimised disappeared workspace", "A program that is open has a small mark next to its picture in the dock. Click the picture and its window comes back.\n\nIf not, look at the four little squares near the clock: each is a desktop of its own. A dot means there are windows. Alt+Tab goes through all open windows.", &[]),
    topic("Make everything larger", "small text size eyes read zoom big bigger larger glasses", "In Looks, under Desktop, choose 2 x or 3 x for the size of the pixels: text, pictures and buttons all grow. The pointer can be made larger there, too.\n\nThe look \"Contrast\" is black, white and yellow, for people who do not see well.", &[("Open Looks", "mb:looks"), ("Accessibility", "Settings:Access")]),
    topic("Change the colours and wallpaper", "background theme design picture dark light", "Open Looks. Click a look, an accent colour or a wallpaper: it changes at once, and you can always change it back.\n\nFor your own photo, open it and press \"As wallpaper\".", &[("Open Looks", "mb:looks")]),
    topic("Make it louder or quieter", "sound volume mute speaker headphones no", "Use the loudness keys on the keyboard, or click the little loudspeaker near the clock and drag the bar.\n\nNo sound at all? Open Sound and look whether something is muted.", &[("Open Sound", "mb:sound")]),
    topic("Take a picture of the screen", "screenshot print capture", "Press the key Print (also PrtSc). The picture is saved in your folder Pictures.\n\nThe button Screenshot in the panel near the clock does the same.", &[("Open the Picture Viewer", "mb:view")]),
    topic("Get more programs", "install app software download games", "Get Programs has programs chosen for you: for the office, photos, learning, and games. Click Get and type your password; the program then is in Programs, under More.\n\nThey are all free.", &[("Get Programs", "mb:shop")]),
    topic("Turn the computer off", "shut down power restart sleep exit", "Save your work, open Programs and click \"Shut down\" at the bottom. Wait until the screen is dark.\n\nPlease do not just pull the plug: something may still be being saved.", &[("Shut down…", "Shutdown")]),
    topic("Lock the screen", "password away private leave", "Press the logo key and L, or click Lock in Programs. Your windows stay open, and your password brings them back.", &[("Lock now", "Lock")]),
    topic("Change my password", "login security", "Open the password page: it asks for the one you have now, then twice for the new one. While you type, nothing is shown; that is normal.", &[("Change the password", "Settings:Password")]),
    topic("Keep Megabyte up to date", "update upgrade version new security", "A note tells you when there is something new. Updates keep your files and settings, and the last one can be undone.", &[("Look for updates", "Settings:Update")]),
    topic("Stop a program that hangs", "frozen stuck crash slow busy not answer", "Close its window with the cross. If that does not help, wait some seconds and look in the System Monitor what keeps the computer busy.\n\nStarting the computer again solves many riddles.", &[("System Monitor", "mb:monitor")]),
    topic("Connect headphones, a mouse or a keyboard", "bluetooth wireless pair speaker", "With a cable, just plug them in. Wireless ones: switch them on so that they can be found (often by holding a button until a light blinks), then choose them under Bluetooth.", &[("Bluetooth", "Settings:Bluetooth")]),
    topic("Share the computer with somebody", "user account family child guest", "Everybody can have a name and password of their own, with their own files, wallpaper and settings. Add people under Users.", &[("Users", "Settings:Users")]),
    topic("Keep a copy of my files", "backup safe save usb disk lost", "Backup keeps an encrypted copy on a USB stick, another computer or a network drive, and brings back any file from it.\n\nDo it now and then: every disk breaks one day.", &[("Open Backup", "Backup")]),
    topic("Rest my eyes in the evening", "night light blue warm sleep tired", "Night light makes the screen warmer and takes out blue light. Switch it on in the panel near the clock, or let it come by itself every evening in Looks, under Desktop.", &[("Open Looks", "mb:looks")]),
    topic("Work faster with keys", "keyboard shortcut super keys hotkeys", "Logo key: Programs, then type\nCtrl+Space: find anything\nAlt+Tab: the next window\nAlt+F4: close the window\nLogo+Left, Right: fill half the screen\nLogo+Up: as large as the screen\nLogo+D: show the desktop\nLogo+E: Files     Logo+L: lock\nLogo+1 to 4: another desktop\nPrint: a picture of the screen\nF1: this help", &[]),
    topic("What is the Terminal?", "command line text shell", "There you tell the computer what to do in words instead of clicks. You never need it, but many people like it. Do not type commands there that somebody you do not know tells you to.", &[("Open the Terminal", "Terminal")]),
];

/// The topics for what is typed, best first.
pub fn topics(q: &str) -> Vec<usize> {
    let q = q.to_lowercase();
    let words: Vec<&str> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1 && !["how", "do", "to", "the", "my", "is", "can", "what", "an", "it"].contains(w)).collect();
    if words.is_empty() {
        return (0..TOPICS.len()).collect();
    }
    let mut v: Vec<(usize, usize)> = TOPICS
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let has = |s: &str, w: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w));
            let rank = words.iter().map(|w| if has(t.title, w) { Some(0) } else if has(t.words, w) { Some(1) } else if has(t.text, w) { Some(3) } else { None }).sum::<Option<usize>>()?;
            Some((rank, i))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, i)| i).collect()
}

/// The topic for a program one is in.
pub fn topic_for(app: &str) -> usize {
    TOPICS.iter().position(|t| t.go.first().is_some_and(|g| g.1 == app)).unwrap_or(0)
}

// --- Help ------------------------------------------------------------------------------------
pub struct Help {
    field: Field,
    at: usize,
    top: i32,
    rows: i32,
    asks: Vec<Ask>,
}
const HELP_W: i32 = 262;

impl Help {
    pub fn new(path: Option<&Path>) -> Help {
        let mut h = Help { field: Field::default(), at: 0, top: 0, rows: 1, asks: vec![] };
        if let Some(p) = path {
            h.open(p);
        }
        h
    }
    fn go(i: i32, n: i32, r: Rect) -> Rect {
        Rect::new(r.x + HELP_W + 26, r.bottom() - 44 - (n - 1 - i) * 36, (r.w - HELP_W - 50).min(260), 30)
    }
}

impl Native for Help {
    fn title(&self) -> String {
        "Help".into()
    }
    fn size(&self) -> (i32, i32) {
        (720, 470)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.text(r.x + 14, r.y + 12, "How do I…", l.accent);
        self.field.draw(c, Rect::new(r.x + 12, r.y + 34, HELP_W - 10, 30), l, true);
        if self.field.text.is_empty() {
            c.text(r.x + 26, r.y + 41, "Type what you want to do", l.dim);
        }
        let b = Rect::new(r.x + 12, r.y + 72, HELP_W - 10, r.h - 84);
        well(c, b, l);
        let b = b.inset(4);
        let v = topics(&self.field.get());
        self.rows = (b.h / 26).max(1);
        self.top = self.top.clamp(0, (v.len() as i32 - self.rows).max(0));
        let old = c.push_clip(b);
        for (k, i) in v.iter().enumerate().skip(self.top as usize).take(self.rows as usize + 1) {
            let q = Rect::new(b.x, b.y + (k as i32 - self.top) * 26, b.w - 9, 26);
            let on = *i == self.at;
            if on {
                c.chip(q, l.accent);
            }
            c.text_fit(q.x + 8, q.y + 5, q.w - 12, TOPICS[*i].title, if on { l.on_accent } else { l.text });
        }
        if v.is_empty() {
            c.text_center(Rect::new(b.x, b.y + 20, b.w, 18), "Nothing about that, sorry", l.dim);
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(b.right() - 7, b.y, 7, b.h), self.top, self.rows, v.len() as i32, l);
        let t = &TOPICS[self.at];
        let x = r.x + HELP_W + 26;
        let icon = t.go.first().map_or("mb:help", |g| g.1);
        icons::draw(c, x, r.y + 20, 3, icon, "", "");
        let lines = wrap(t.title, (r.w - HELP_W - 110).max(60) / 2);
        for (i, s) in lines.iter().take(2).enumerate() {
            c.text_big(x + 62, r.y + if lines.len() > 1 { 12 } else { 28 } + 32 * i as i32, s, l.text, 2);
        }
        c.fill(Rect::new(x, r.y + 82, r.w - HELP_W - 50, 2), l.accent);
        for (i, s) in wrap(t.text, r.w - HELP_W - 50).iter().enumerate() {
            let y = r.y + 98 + 18 * i as i32;
            if y < r.bottom() - 60 {
                c.text(x, y, s, l.text);
            }
        }
        let n = t.go.len() as i32;
        for (i, (label, _)) in t.go.iter().enumerate() {
            button(c, Help::go(i as i32, n, r), label, l, i == 0);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        let v = topics(&self.field.get());
        let i = v.iter().position(|t| *t == self.at).unwrap_or(0) as i32;
        let to = match k.sym {
            Sym::Up => i - 1,
            Sym::Down | Sym::Tab => i + 1,
            Sym::PageUp => i - self.rows,
            Sym::PageDown => i + self.rows,
            Sym::Enter => {
                if let Some(g) = TOPICS[self.at].go.first() {
                    self.asks.push(Ask::Start(g.1.into()));
                }
                return true;
            }
            Sym::Esc => {
                self.asks.push(Ask::Close);
                return true;
            }
            _ => {
                let used = self.field.key(k);
                if let Some(i) = topics(&self.field.get()).first().filter(|_| used && matches!(k.sym, Sym::Char(_) | Sym::Backspace)) {
                    (self.at, self.top) = (*i, 0);
                }
                return used;
            }
        };
        let to = to.clamp(0, (v.len() as i32 - 1).max(0));
        if let Some(t) = v.get(to as usize) {
            self.at = *t;
            self.top = self.top.min(to).max(to + 1 - self.rows);
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top += n.signum() * 2,
            Mouse::Down(1) | Mouse::Double => {
                let go = TOPICS[self.at].go;
                if let Some(i) = (0..go.len()).find(|i| Help::go(*i as i32, go.len() as i32, r).contains(x, y)) {
                    self.asks.push(Ask::Start(go[i].1.into()));
                } else if x < HELP_W && y >= 76 {
                    if let Some(i) = topics(&self.field.get()).get((self.top + (y - 76) / 26) as usize) {
                        self.at = *i;
                    }
                } else if x < HELP_W {
                    self.field.click(x - 12, HELP_W - 10);
                }
            }
            _ => return false,
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn open(&mut self, p: &Path) -> bool {
        if let Some(i) = p.to_str().and_then(|p| p.parse().ok()).filter(|i| *i < TOPICS.len()) {
            self.at = i;
            self.field = Field::default();
            self.top = (i as i32 - 4).max(0);
        }
        true
    }
    fn dump(&self) -> String {
        let t = &TOPICS[self.at];
        format!("{}\n{}\n{:?}", t.title, t.text, t.go)
    }
}

// --- Settings ----------------------------------------------------------------------------------
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub help: String,
}

/// The pages of Settings on this computer (settings --list).
pub fn pages() -> Vec<Page> {
    let out = Command::new(format!("{}/apps/settings", LIB)).arg("--list").env("KB_MEGABYTE", "1").stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.map_or(vec![], |o| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f.len() == 3).then(|| Page { id: f[0].into(), title: f[1].into(), help: f[2].into() })
            })
            .collect()
    })
}

/// What Looks has, as pages of Settings.
pub const LOOKS_PAGES: [(&str, &str, &str); 4] = [
    ("Looks", "Colours", "The look and the accent colour"),
    ("Wallpaper", "Wallpaper", "The picture on your desktop"),
    ("Screen", "Desktop and text size", "Larger text, the dock, the pointer, a cat"),
    ("Saver", "Screen saver", "What moves while you are away"),
];
/// Parts of Settings: the name, the pages in it, its picture.
const GROUPS: [(&str, &str, &str); 4] = [
    ("Looks and sound", " Looks Wallpaper Screen Saver Sound Tiles Access ", "mb:looks"),
    ("Connections", " Wi-Fi Bluetooth Network Printers Email Hotspot Remote ", "Settings:Wi-Fi"),
    ("People", " Users Password Login Parental ", "Users"),
    ("This computer", "", "OpenX"),
];

pub struct Prefs {
    field: Field,
    all: Vec<Page>,
    news: Option<Receiver<Vec<Page>>>,
    /// The part shown: 0 all of them, then the groups.
    part: usize,
    /// Each page: which one, and where it is drawn.
    spots: Vec<(usize, Rect)>,
    over: Option<usize>,
    top: i32,
    high: i32,
    asks: Vec<Ask>,
}
const PARTS_W: i32 = 184;

impl Prefs {
    pub fn new() -> Prefs {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut v = pages();
            // the pages of Looks come first, each by itself
            v.retain(|p| !LOOKS_PAGES.iter().any(|o| o.0 == p.id));
            let own = LOOKS_PAGES.iter().map(|(i, t, h)| Page { id: i.to_string(), title: t.to_string(), help: h.to_string() });
            v.splice(0..0, own);
            let _ = tx.send(v);
        });
        Prefs { field: Field::default(), all: vec![], news: Some(rx), part: 0, spots: vec![], over: None, top: 0, high: 0, asks: vec![] }
    }
    fn group(id: &str) -> usize {
        GROUPS.iter().position(|g| g.1.contains(&format!(" {} ", id))).unwrap_or(GROUPS.len() - 1)
    }
    fn found(&self) -> Vec<usize> {
        let q = self.field.get().to_lowercase().replace('-', "");
        (0..self.all.len())
            .filter(|i| {
                let p = &self.all[*i];
                let t = format!("{} {} {}", p.id, p.title, p.help).to_lowercase().replace('-', "");
                (!q.is_empty() || self.part == 0 || Prefs::group(&p.id) == self.part - 1) && q.split_whitespace().all(|w| t.contains(w))
            })
            .collect()
    }
    fn go(&mut self, i: usize) {
        self.asks.push(Ask::Start(format!("Settings:{}", self.all[i].id)));
    }
    fn part_box(i: usize) -> Rect {
        Rect::new(10, 62 + i as i32 * 40, PARTS_W - 20, 34)
    }
}

impl Native for Prefs {
    fn title(&self) -> String {
        "Settings".into()
    }
    fn size(&self) -> (i32, i32) {
        (780, 520)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        // the parts at the left
        let side = Rect::new(r.x, r.y, PARTS_W, r.h);
        c.fill(side, mix(l.panel, l.line, 70));
        c.fill(Rect::new(side.right(), r.y, 1, r.h), mix(l.panel, l.text, 50));
        c.text_big(r.x + 18, r.y + 16, "Settings", l.text, 2);
        for (i, (name, icon)) in [("Everything", "Settings")].into_iter().chain(GROUPS.iter().map(|g| (g.0, g.2))).enumerate() {
            let q = Prefs::part_box(i).shift(r.x, r.y);
            let on = i == self.part && self.field.text.is_empty();
            if on {
                c.chip(q, l.accent);
            }
            icons::draw(c, q.x + 9, q.y + 9, 1, icon, "", "");
            c.text_fit(q.x + 34, q.y + 9, q.w - 40, name, if on { l.on_accent } else { l.text });
        }
        let b = Rect::new(side.right() + 1, r.y, r.w - PARTS_W - 1, r.h);
        self.field.draw(c, Rect::new(b.x + 16, r.y + 14, b.w - 32, 32), l, true);
        if self.field.text.is_empty() {
            c.text(b.x + 32, r.y + 22, "What would you like to change?", l.dim);
        }
        self.spots.clear();
        let v = self.found();
        let b = Rect::new(b.x, r.y + 56, b.w, r.h - 56);
        let old = c.push_clip(b);
        let cols = ((b.w - 24) / 250).max(1);
        let w = (b.w - 34 - (cols - 1) * 8) / cols;
        let mut y = b.y + 2 - self.top;
        for (g, (name, ..)) in GROUPS.iter().enumerate() {
            let mine: Vec<usize> = v.iter().copied().filter(|i| Prefs::group(&self.all[*i].id) == g).collect();
            if mine.is_empty() {
                continue;
            }
            c.text(b.x + 18, y + 4, name, l.accent);
            y += 28;
            for (k, i) in mine.iter().enumerate() {
                let q = Rect::new(b.x + 16 + k as i32 % cols * (w + 8), y + k as i32 / cols * 60, w, 54);
                let p = &self.all[*i];
                let on = self.over == Some(*i);
                c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
                c.chip_in(q, 1, if on { mix(l.panel, l.accent, 60) } else { mix(l.panel, l.text, 14) });
                icons::draw(c, q.x + 11, q.y + 11, 2, &format!("Settings:{}", p.id), &fit(&p.title, 20), "system");
                c.text_fit(q.x + 55, q.y + 10, q.w - 62, p.title.split(": ").next().unwrap_or(""), l.text);
                c.text_fit(q.x + 55, q.y + 28, q.w - 62, &p.help, l.dim);
                self.spots.push((*i, q.shift(-r.x, -r.y)));
            }
            y += (mine.len() as i32 + cols - 1) / cols * 60 + 8;
        }
        self.high = y + self.top - b.y;
        if v.is_empty() {
            c.text_center(Rect::new(b.x, b.y + 30, b.w, 18), if self.news.is_some() { "One moment…" } else { "There is no setting for that. Try Help (F1)." }, l.dim);
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(b.right() - 9, b.y, 7, b.h - 6), self.top, b.h, self.high, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Enter => {
                if let Some(i) = self.over.filter(|i| self.found().contains(i)).or(self.found().first().copied()) {
                    self.go(i);
                }
            }
            Sym::Down | Sym::Up | Sym::Tab => {
                let v: Vec<usize> = self.spots.iter().map(|s| s.0).collect();
                let at = v.iter().position(|i| Some(*i) == self.over);
                let to = match (at, k.sym) { (None, _) => 0, (Some(i), Sym::Up) => i.saturating_sub(1), (Some(i), _) => (i + 1).min(v.len().saturating_sub(1)) };
                self.over = v.get(to).copied();
                if let Some((_, q)) = self.spots.get(to) {
                    self.top = (self.top + (q.y - 90).min(0) + (q.bottom() - 500).max(0)).max(0);
                }
            }
            Sym::Esc if !self.field.text.is_empty() => self.field = Field::default(),
            Sym::Esc => self.asks.push(Ask::Close),
            _ => {
                (self.top, self.over) = (0, None);
                return self.field.key(k);
            }
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        let at = if y < 56 { None } else { self.spots.iter().find(|s| s.1.contains(x, y)).map(|s| s.0) };
        match m {
            Mouse::Move => return std::mem::replace(&mut self.over, at) != at,
            Mouse::Wheel(n) => self.top = (self.top + n * 14).clamp(0, (self.high - r.h + 60).max(0)),
            Mouse::Down(1) if x < PARTS_W => {
                if let Some(i) = (0..=GROUPS.len()).find(|i| Prefs::part_box(*i).contains(x, y)) {
                    (self.part, self.top, self.over, self.field) = (i, 0, None, Field::default());
                }
            }
            Mouse::Down(1) if y < 50 => self.field.click(x - PARTS_W - 17, r.w - PARTS_W - 33),
            Mouse::Down(1) => {
                if let Some(i) = at {
                    self.go(i);
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if let Some(v) = self.news.as_ref().and_then(|n| n.try_recv().ok()) {
            (self.all, self.news) = (v, None);
            return true;
        }
        false
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        self.found().iter().map(|i| format!("{} | {} | {}", self.all[*i].id, self.all[*i].title, self.all[*i].help)).collect::<Vec<_>>().join("\n")
    }
}

// --- the first look around ------------------------------------------------------------------------
pub struct Welcome {
    page: usize,
    s: HashMap<&'static str, String>,
    thumbs: Vec<Canvas>,
    name: String,
    asks: Vec<Ask>,
}
const SIZES: [(&str, &str); 4] = [("0", "Automatic"), ("1", "Small"), ("2", "Large"), ("3", "Largest")];
type Choice = (&'static str, &'static str, &'static [(&'static str, &'static str)]);
const WISHES: [Choice; 4] = [
    ("scale", "Text and pictures", &SIZES),
    ("pointer", "Mouse pointer", &[("1", "Normal"), ("2", "Large"), ("3", "Larger"), ("4", "Huge")]),
    ("dock", "The dock is", &[("left", "Left"), ("bottom", "Bottom"), ("right", "Right"), ("top", "Top")]),
    ("cat", "A cat on the desktop", &[("0", "No, thank you"), ("1", "Yes, please!")]),
];
const HINTS: [(&str, &str, &str); 4] = [
    ("mb:about", "Everything starts at the M", "Click the M in the dock, or press the logo key. Then choose, or type what you want."),
    ("OpenX", "Windows", "Drag them by the title. The three buttons: put away, as large as the screen, close."),
    ("Find", "The right mouse button", "Right-click on files, the desktop and programs to see what you can do with them."),
    ("Help", "Stuck? Press F1", "Help answers \"How do I…?\" and opens the right program for it."),
];
const FIRST: [(&str, &str); 6] = [("Settings:Wi-Fi", "Connect to Wi-Fi"), ("mb:browser", "Browse the web"), ("mb:shop", "Get more programs"), ("mb:edit", "Write something"), ("mb:solitaire", "Play a game"), ("mb:help", "Read the help")];

impl Welcome {
    pub fn new(s: &Settings) -> Welcome {
        let names = [("look", "dusk"), ("accent", ""), ("scale", "0"), ("pointer", "1"), ("dock", "left"), ("cat", "0")];
        let user = std::env::var("USER").unwrap_or_default();
        let name = std::fs::read_to_string("/etc/passwd").ok().and_then(|t| t.lines().map(|l| l.split(':').map(String::from).collect::<Vec<_>>()).find(|f| f.len() > 4 && f[0] == user && !user.is_empty()).map(|f| f[4].split([',', ' ']).next().unwrap_or("").to_string())).filter(|n| !n.is_empty()).unwrap_or(user);
        Welcome { page: 0, s: names.into_iter().map(|(k, d)| (k, s.get(k, d))).collect(), thumbs: vec![], name, asks: vec![] }
    }
    fn set(&mut self, k: &'static str, v: &str) {
        self.s.insert(k, v.into());
        self.asks.push(Ask::Set(k, v.into()));
    }
    fn thumb(i: i32) -> Rect {
        Rect::new(26 + i % 3 * 194, 88 + i / 3 * 134, 180, 124)
    }
    fn wish(row: i32, i: i32) -> Rect {
        Rect::new(204 + i * 98 + if row == 3 { i * 52 } else { 0 }, 98 + row * 56, if row == 3 { 146 } else { 94 }, 32)
    }
    fn first(i: i32) -> Rect {
        Rect::new(26 + i % 2 * 292, 96 + i / 2 * 76, 278, 64)
    }
    const BACK: Rect = Rect::new(26, 388, 100, 32);
    const NEXT: Rect = Rect::new(470, 388, 126, 32);
}

impl Native for Welcome {
    fn title(&self) -> String {
        "Welcome".into()
    }
    fn size(&self) -> (i32, i32) {
        (622, 436)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let head = |c: &mut Canvas, t: &str, more: &str| {
            c.text_big(r.x + 26, r.y + 20, t, l.text, 2);
            c.text(r.x + 27, r.y + 58, more, l.dim);
        };
        match self.page {
            0 => {
                let q = Rect::new(r.x, r.y, r.w, 190);
                let w = wallpaper("hills", l, r.w.clamp(1, 900), 190);
                let old = c.push_clip(q);
                c.blit(&w.px, w.w, w.h, q.x, q.y);
                c.set_clip(old);
                icons::logo(c, r.x + 26 + 3, r.y + 39 + 3, 15, [l.line, l.line]);
                icons::logo(c, r.x + 26, r.y + 39, 15, [l.accent, l.glow]);
                let hello = if self.name.is_empty() { "Hello!".to_string() } else { format!("Hello, {}!", self.name) };
                let hello = fit(&hello, 200);
                c.text_big(r.x + 157, r.y + 63, &hello, l.line, 2);
                c.text_big(r.x + 155, r.y + 61, &hello, 0xffffff, 2);
                for (d, ink) in [(2, l.line), (0, 0xffffff)] {
                    c.text_big(r.x + 155 + d, r.y + 101 + d, "Welcome to Megabyte", if d > 0 { mix(l.line, 0, luma(l.line).min(200)) } else { ink }, 2);
                }
                let t = "This is your computer now. In the next minute you choose how it should look, and see how to get around.\n\nNothing here can break anything, and all of it can be changed again at any time.";
                for (i, s) in wrap(t, r.w - 60).iter().enumerate() {
                    c.text(r.x + 28, r.y + 214 + 20 * i as i32, s, l.text);
                }
            }
            1 => {
                head(c, "How should it look?", "Click one: it changes at once.");
                if self.thumbs.is_empty() {
                    self.thumbs = LOOKS.iter().map(|k| wallpaper("hills", k, 174, 96)).collect();
                }
                for (i, k) in LOOKS.iter().enumerate() {
                    let q = Welcome::thumb(i as i32).shift(r.x, r.y);
                    let on = k.id == self.s["look"];
                    let ring = if on { l.accent } else { l.line };
                    c.chip(q, ring);
                    let cut = c.corners(q, corner(q));
                    let q = q.inset(3);
                    c.fill(q, k.panel);
                    c.blit(&self.thumbs[i].px, 174, 96, q.x, q.y);
                    c.fill(Rect::new(q.x, q.y, 12, 96), k.panel);
                    c.fill(Rect::new(q.x + 3, q.y + 4, 6, 6), k.accent);
                    let w = Rect::new(q.x + 44, q.y + 20, 96, 56);
                    c.fill(w.shift(3, 3), k.line);
                    c.fill(w, k.line);
                    c.fill(w.inset(1), k.panel);
                    c.fill(Rect::new(w.x + 1, w.y + 1, w.w - 2, 11), k.accent);
                    for (n, wide) in [62, 78, 40].into_iter().enumerate() {
                        c.fill(Rect::new(w.x + 8, w.y + 20 + n as i32 * 9, wide, 3), if n == 0 { k.text } else { k.dim });
                    }
                    c.text_center(Rect::new(q.x, q.bottom() - 21, q.w, 18), k.name, k.text);
                    c.cut(&cut, ring);
                }
            }
            2 => {
                head(c, "Is it comfortable?", "Make things as large as you like them.");
                for (row, (k, label, v)) in WISHES.iter().enumerate() {
                    c.text(r.x + 28, r.y + 106 + 56 * row as i32, label, l.text);
                    for (i, (id, name)) in v.iter().enumerate() {
                        button(c, Welcome::wish(row as i32, i as i32).shift(r.x, r.y), name, l, *id == self.s[k]);
                    }
                }
                if self.s["cat"] == "1" {
                    Cat::picture(c, r.x + 520, r.y + 318, 3, 0, false);
                }
            }
            3 => {
                head(c, "Good to know", "Four things, and you can find the rest yourself.");
                for (i, (icon, t, more)) in HINTS.iter().enumerate() {
                    let q = Rect::new(r.x + 26, r.y + 88 + 72 * i as i32, r.w - 52, 64);
                    well(c, q, l);
                    if i == 0 { icons::logo(c, q.x + 14, q.y + 14, 5, [l.accent, l.glow]) } else { icons::draw(c, q.x + 16, q.y + 16, 2, icon, "", "") }
                    c.text(q.x + 66, q.y + 8, t, l.accent);
                    for (n, s) in wrap(more, q.w - 78).iter().take(2).enumerate() {
                        c.text(q.x + 66, q.y + 26 + 17 * n as i32, s, l.text);
                    }
                }
            }
            _ => {
                head(c, "What first?", "This page is in Programs, too: Welcome.");
                for (i, (id, t)) in FIRST.iter().enumerate() {
                    let q = Welcome::first(i as i32).shift(r.x, r.y);
                    button(c, q, "", l, false);
                    icons::draw(c, q.x + 16, q.y + 15, 2, id, "", "");
                    c.text(q.x + 64, q.y + 22, t, l.text);
                }
            }
        }
        for i in 0..5 {
            c.chip(Rect::new(r.x + r.w / 2 - 45 + i * 18, r.y + 399, 10, 10), if i as usize == self.page { l.accent } else { l.idle });
        }
        if self.page > 0 {
            button(c, Welcome::BACK.shift(r.x, r.y), "Back", l, false);
        }
        button(c, Welcome::NEXT.shift(r.x, r.y), ["Let's go", "Next", "Next", "Next", "Done"][self.page], l, true);
    }
    fn key(&mut self, k: &Key) -> bool {
        match k.sym {
            Sym::Enter | Sym::Right | Sym::Char(' ') if self.page < 4 => self.page += 1,
            Sym::Left | Sym::Backspace if self.page > 0 => self.page -= 1,
            Sym::Enter | Sym::Esc => self.asks.push(Ask::Close),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if Welcome::NEXT.contains(x, y) {
            if self.page < 4 { self.page += 1 } else { self.asks.push(Ask::Close) }
            return true;
        }
        if Welcome::BACK.contains(x, y) && self.page > 0 {
            self.page -= 1;
            return true;
        }
        match self.page {
            1 => {
                if let Some(i) = (0..LOOKS.len()).find(|i| Welcome::thumb(*i as i32).contains(x, y)) {
                    self.set("accent", "");
                    self.set("look", LOOKS[i].id);
                }
            }
            2 => {
                for (row, (k, _, v)) in WISHES.iter().enumerate() {
                    if let Some(i) = (0..v.len()).find(|i| Welcome::wish(row as i32, *i as i32).contains(x, y)) {
                        self.set(k, v[i].0);
                    }
                }
            }
            4 => {
                if let Some(i) = (0..FIRST.len()).find(|i| Welcome::first(*i as i32).contains(x, y)) {
                    self.asks.push(Ask::Start(FIRST[i].0.into()));
                }
            }
            _ => {}
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("page {} {:?}", self.page, self.s["look"])
    }
}

// --- programs to get ----------------------------------------------------------------------------------
#[derive(Clone, Debug)]
struct Ware {
    id: String,
    package: String,
    desktop: String,
    cat: String,
    name: String,
    help: String,
    mb: String,
    there: bool,
}
pub struct Shop {
    all: Vec<Ware>,
    cats: Vec<String>,
    cat: usize,
    top: i32,
    rows: i32,
    looked: Instant,
    asks: Vec<Ask>,
}
const SHOP_ROW: i32 = 58;
const ARCH: &str = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" };

impl Shop {
    pub fn new() -> Shop {
        Shop::with(&std::fs::read_to_string("/usr/share/kilobyte/shop.tsv").unwrap_or_default())
    }
    fn with(list: &str) -> Shop {
        let all: Vec<Ware> = list
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let f: Vec<&str> = l.split('|').collect();
                (f.len() == 7).then(|| Ware { id: f[0].into(), package: f[1].split(' ').next().unwrap_or("").into(), desktop: f[2].into(), cat: f[3].into(), name: f[4].into(), help: f[5].into(), mb: f[6].into(), there: false })
            })
            .collect();
        let mut cats = vec!["All".to_string()];
        for w in &all {
            if !cats.contains(&w.cat) {
                cats.push(w.cat.clone());
            }
        }
        let mut s = Shop { all, cats, cat: 0, top: 0, rows: 1, looked: Instant::now(), asks: vec![] };
        s.look();
        s
    }
    /// Which are installed; true when that changed.
    fn look(&mut self) -> bool {
        let mut new = false;
        for w in &mut self.all {
            // its entry in the menu, as the package itself says
            let list = std::fs::read_to_string(format!("/var/lib/dpkg/info/{}.list", w.package)).or_else(|_| std::fs::read_to_string(format!("/var/lib/dpkg/info/{}:{}.list", w.package, ARCH))).unwrap_or_default();
            if let Some(d) = list.lines().filter_map(|l| l.strip_prefix("/usr/share/applications/")?.strip_suffix(".desktop")).find(|d| !d.contains('/')) {
                w.desktop = d.to_string();
            }
            let there = Path::new("/usr/share/applications").join(format!("{}.desktop", w.desktop)).exists();
            new |= std::mem::replace(&mut w.there, there) != there;
        }
        new
    }
    fn shown(&self) -> Vec<usize> {
        (0..self.all.len()).filter(|i| self.cat == 0 || self.all[*i].cat == self.cats[self.cat]).collect()
    }
    fn tab(&self, i: usize) -> Rect {
        Rect::new(12, 74 + i as i32 * 32, 134, 28)
    }
    fn row(&self, k: i32, r: Rect) -> Rect {
        Rect::new(158, 74 + k * SHOP_ROW, r.w - 178, SHOP_ROW - 6)
    }
    fn buttons(q: Rect) -> [Rect; 2] {
        [Rect::new(q.right() - 84, q.y + 11, 74, 28), Rect::new(q.right() - 166, q.y + 11, 76, 28)]
    }
    fn run(&mut self, what: &str, i: usize) {
        let w = &self.all[i];
        let title = format!("{} {}", if what == "--get" { "Getting" } else { "Removing" }, w.name);
        self.asks.push(Ask::Run("Store".into(), title, vec![format!("{}/apps/store", LIB), what.into(), w.id.clone()]));
    }
}

impl Native for Shop {
    fn title(&self) -> String {
        "Get Programs".into()
    }
    fn size(&self) -> (i32, i32) {
        (700, 500)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        c.text_big(r.x + 14, r.y + 10, "Get Programs", l.text, 2);
        c.text_fit(r.x + 15, r.y + 48, r.w - 30, "All of them are free. You need the Internet and your password.", l.dim);
        for (i, t) in self.cats.iter().enumerate() {
            button(c, self.tab(i).shift(r.x, r.y), t, l, i == self.cat);
        }
        let v = self.shown();
        self.rows = ((r.h - 80) / SHOP_ROW).max(1);
        self.top = self.top.clamp(0, (v.len() as i32 - self.rows).max(0));
        for (k, i) in v.iter().skip(self.top as usize).take(self.rows as usize).enumerate() {
            let q = self.row(k as i32, r).shift(r.x, r.y);
            let w = &self.all[*i];
            well(c, q, l);
            let kind = match w.cat.as_str() { "Office" => "main", "Pictures" => "media", "Music and film" => "internet", "Learning" => "accessories", "Games" => "games", _ => "native" };
            let sign: String = w.name.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
            icons::draw(c, q.x + 11, q.y + 10, 2, "", &sign, kind);
            let wide = q.w - 56 - if w.there { 170 } else { 90 };
            let x = c.text_fit(q.x + 54, q.y + 8, wide, &w.name, l.text);
            if !w.there {
                c.text_fit(x + 10, q.y + 8, (wide - (x - q.x - 54) - 10).max(0), &format!("{} MB", w.mb), mix(l.dim, l.well, 60));
            }
            c.text_fit(q.x + 54, q.y + 27, wide, &w.help, l.dim);
            let [a, b] = Shop::buttons(q);
            button(c, a, if w.there { "Open" } else { "Get" }, l, !w.there);
            if w.there {
                button(c, b, "Remove", l, false);
            }
        }
        if self.all.is_empty() {
            c.text_center(r, "The list of programs is not here", l.dim);
        }
        scroll_mark(c, Rect::new(r.right() - 14, r.y + 74, 7, self.rows * SHOP_ROW - 6), self.top, self.rows, v.len() as i32, l);
    }
    fn key(&mut self, k: &Key) -> bool {
        let n = self.cats.len();
        match k.sym {
            Sym::Up => self.top -= 1,
            Sym::Down => self.top += 1,
            Sym::PageUp => self.top -= self.rows,
            Sym::PageDown => self.top += self.rows,
            Sym::Tab => (self.cat, self.top) = ((self.cat + 1) % n, 0),
            Sym::Esc => self.asks.push(Ask::Close),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top += n.signum(),
            Mouse::Down(1) => {
                if let Some(i) = (0..self.cats.len()).find(|i| self.tab(*i).contains(x, y)) {
                    (self.cat, self.top) = (i, 0);
                }
                let v = self.shown();
                for k in 0..self.rows {
                    let Some(i) = v.get((self.top + k) as usize).copied() else { break };
                    let [a, b] = Shop::buttons(self.row(k, r));
                    let there = self.all[i].there;
                    if a.contains(x, y) {
                        if there {
                            let id = format!("Apt:{}", self.all[i].desktop);
                            self.asks.push(Ask::Start(id));
                        } else {
                            self.run("--get", i);
                        }
                    } else if there && b.contains(x, y) {
                        self.run("--remove", i);
                    }
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.looked.elapsed() < Duration::from_secs(1) {
            return false;
        }
        self.looked = Instant::now();
        let new = self.look();
        if new {
            self.asks.push(Ask::Programs);
        }
        new
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        self.shown().iter().map(|i| format!("{} {}", self.all[*i].name, if self.all[*i].there { "installed" } else { "" })).collect::<Vec<_>>().join("\n")
    }
}

// --- sticky notes ----------------------------------------------------------------------------------------
const PAPERS: [u32; 6] = [0xffe27a, 0xffb8c9, 0xa8e6a3, 0xa9d8ff, 0xd9c2ff, 0xffffff];

pub fn stickies_dir() -> PathBuf {
    home().join(".local/share/megabyte/notes")
}
/// The notes there are, oldest first.
pub fn stickies() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(stickies_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    v.sort();
    v
}

pub struct Sticky {
    path: PathBuf,
    paper: usize,
    area: Area,
    drag: bool,
    asks: Vec<Ask>,
    saved: Instant,
    gone: bool,
}

impl Sticky {
    /// The note in this file, or a new one. Its first line is the paper's number.
    pub fn new(path: Option<&Path>) -> Sticky {
        let path = path.map_or_else(|| {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
            stickies_dir().join(format!("{:014}.txt", t))
        }, Path::to_path_buf);
        let t = std::fs::read_to_string(&path).ok();
        let (paper, text) = match t.as_deref().and_then(|t| t.split_once('\n')) {
            Some((n, t)) => (n.trim().parse::<usize>().unwrap_or(0) % PAPERS.len(), t.to_string()),
            None => (stickies().len() % 5, String::new()),
        };
        Sticky { path, paper, area: Area::new(&text), drag: false, asks: vec![], saved: Instant::now(), gone: false }
    }
    fn save(&mut self) {
        self.area.changed = false;
        if self.gone {
            return;
        }
        if self.area.text().trim().is_empty() {
            let _ = std::fs::remove_file(&self.path);
            return;
        }
        let _ = std::fs::create_dir_all(stickies_dir());
        let _ = std::fs::write(&self.path, format!("{}\n{}", self.paper, self.area.text()));
    }
    fn colour(i: i32, r: Rect) -> Rect {
        Rect::new(8 + i * 22, r.h - 22, 16, 16)
    }
    fn bin(r: Rect) -> Rect {
        Rect::new(r.w - 26, r.h - 24, 20, 20)
    }
}

impl Native for Sticky {
    fn title(&self) -> String {
        let first: String = self.area.lines.first().map_or(String::new(), |l| l.iter().collect());
        if first.trim().is_empty() { "Note".into() } else { fit(first.trim(), 130) }
    }
    fn size(&self) -> (i32, i32) {
        (240, 210)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let paper = PAPERS[self.paper];
        c.fill(r, paper);
        let ink = Look { well: paper, panel: paper, text: 0x2a2433, dim: mix(paper, 0x2a2433, 120), accent: mix(paper, 0x2a2433, 190), on_accent: paper, ..*l };
        self.area.draw(c, Rect::new(r.x + 4, r.y + 8, r.w - 6, r.h - 36), &ink, true);
        if self.area.lines.len() == 1 && self.area.lines[0].is_empty() {
            c.text(r.x + 20, r.y + 8, "Write something down…", ink.dim);
        }
        for (i, p) in PAPERS.iter().enumerate() {
            let q = Sticky::colour(i as i32, r).shift(r.x, r.y);
            c.round(q, 5, if i == self.paper { 0x2a2433 } else { mix(paper, 0x2a2433, 70) });
            c.round(q.inset(2), 4, *p);
        }
        let b = Sticky::bin(r).shift(r.x, r.y);
        icons::draw(c, b.x + 2, b.y + 2, 1, "Trash", "", "");
    }
    fn key(&mut self, k: &Key) -> bool {
        if k.sym == Sym::F(1) {
            return false;
        }
        self.area.key(k)
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Down(1) | Mouse::Double if y > r.h - 28 => {
                if let Some(i) = (0..PAPERS.len()).find(|i| Sticky::colour(*i as i32, r).contains(x, y)) {
                    self.paper = i;
                    self.save();
                } else if Sticky::bin(r).contains(x, y) {
                    self.gone = true;
                    if self.path.exists() {
                        self.asks.push(Ask::Discard(vec![self.path.clone()]));
                    }
                    self.asks.push(Ask::Close);
                }
            }
            Mouse::Down(1) => {
                self.area.click(x - 8, y - 8, false);
                self.drag = true;
            }
            Mouse::Double => self.area.word(),
            Mouse::Move if self.drag => self.area.click(x - 8, y - 8, true),
            Mouse::Up(_) => self.drag = false,
            Mouse::Wheel(n) => self.area.scroll(n),
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        if self.area.changed && self.saved.elapsed() > Duration::from_millis(700) {
            self.saved = Instant::now();
            self.save();
        }
        false
    }
    fn closing(&mut self) -> bool {
        self.save();
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn paste(&mut self, t: &str) -> bool {
        self.area.insert(t);
        true
    }
    fn copy(&self) -> Option<String> {
        self.area.copy()
    }
    fn dump(&self) -> String {
        self.area.text()
    }
    fn shows(&self) -> Option<PathBuf> {
        Some(self.path.clone())
    }
}

// --- the cat ------------------------------------------------------------------------------------------------
const TIPS: [&str; 14] = [
    "Meow! Press the logo key and just type what you want.",
    "Did you know? Drag a window to the edge and it fills half the screen.",
    "Purr… Right-click me and the desktop: there is more to find.",
    "Lost something? Ctrl+Space finds it.",
    "Threw it away by mistake? The trash remembers.",
    "Save now and then. Ctrl+S! I would, if I had thumbs.",
    "Looks has a night flight over a city as a screen saver. No mice there, though.",
    "F1 opens the help. I open tins. If only.",
    "You can have a sticky note: right-click the desktop.",
    "Tired eyes? Try Night light, near the clock.",
    "There are more programs in Get Programs. All free, like cats.",
    "Alt+Tab goes from window to window. I go from lap to lap.",
    "The four little squares near the clock are four desktops. I sleep on all of them.",
    "Prrrrr.",
];
const SIT: [&str; 12] = [
    "..#...#.........",
    ".#o#.#o#........",
    ".#ooooo#........",
    "#oeoooeo#.......",
    "#ooopooo#....##.",
    ".#owwwo#....#oo#",
    "..#ooo##.....#o#",
    ".#ooooooo#..#oo#",
    ".#owwoooos##oo#.",
    ".#owwooosso#o#..",
    ".#owwooooooo#...",
    "..##########....",
];
const WALK: [[&str; 12]; 2] = [
    [
        "................",
        "#.........#...#.",
        "#o#......#o#.#o#",
        ".#o#.....#ooooo#",
        ".#o#....#oeoooeo",
        "..#o####ooooopoo",
        "..#ososososowww#",
        "..#ooooooooo###.",
        "..#owwwwwwoo#...",
        "..#o#o##o#o#....",
        ".#o#.#o##o#.....",
        ".##..##.##......",
    ],
    [
        "................",
        "..........#...#.",
        "##.......#o#.#o#",
        "#o#......#ooooo#",
        ".#o#....#oeoooeo",
        "..#o####ooooopoo",
        "..#ososososowww#",
        "..#ooooooooo###.",
        "..#owwwwwwoo#...",
        "...#oo#.#oo#....",
        "...#o#...#o#....",
        "...##....##.....",
    ],
];
const NAP: [&str; 12] = [
    "................",
    "................",
    "................",
    "................",
    ".....######.....",
    "...##osooso##...",
    "..#ooosoosoo#...",
    ".#o#o#ooooooo#..",
    ".#ooooo#ooooo#..",
    ".#-oo-o#wwwoo##.",
    ".#opooo######oo#",
    "..############..",
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mood {
    Sit,
    Walk,
    Nap,
}
pub struct Cat {
    x: f32,
    right: bool,
    mood: Mood,
    until: Instant,
    next: Instant,
    step: usize,
    says: Option<(Vec<String>, Instant)>,
    tip: usize,
    dice: crate::games::Dice,
}
const CAT: i32 = 3;

impl Cat {
    pub fn new() -> Cat {
        let now = Instant::now();
        let mut dice = crate::games::Dice::new();
        let tip = dice.roll(TIPS.len());
        Cat { x: 0.55, right: false, mood: Mood::Sit, until: now + Duration::from_secs(5), next: now, step: 0, says: None, tip, dice }
    }
    /// Frame 0 sits, 1 and 2 walk, 3 sleeps.
    pub fn picture(c: &mut Canvas, x: i32, y: i32, n: i32, frame: usize, right: bool) {
        let art = match frame { 0 => &SIT, 1 | 2 => &WALK[frame - 1], _ => &NAP };
        for (j, row) in art.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                let p = match ch {
                    b'#' | b'-' => 0x2a1d2e,
                    b'o' => 0xf0a04b,
                    b's' => 0xc9702f,
                    b'w' => 0xfff3dc,
                    b'e' => 0x2f7d4a,
                    b'p' => 0xe8798f,
                    _ => continue,
                };
                // (the walking one is drawn going right, the others look left)
                let i = if (frame == 1 || frame == 2) == right { i as i32 } else { 15 - i as i32 };
                c.fill(Rect::new(x + i * n, y + j as i32 * n, n, n), p);
            }
        }
    }
    pub fn place(&self, a: Rect) -> Rect {
        let (w, h) = (16 * CAT, 12 * CAT);
        Rect::new(a.x + 10 + ((a.w - w - 20) as f32 * self.x) as i32, a.bottom() - h - 2, w, h)
    }
    fn bubble(&self, a: Rect) -> Option<Rect> {
        let (lines, _) = self.says.as_ref()?;
        let q = self.place(a);
        let w = lines.iter().map(|t| text_width(t)).max().unwrap_or(0) + 24;
        let h = 17 * lines.len() as i32 + 16;
        Some(Rect::new((q.x + q.w / 2 - w / 2).clamp(a.x + 6, (a.right() - w - 8).max(a.x + 6)), q.y - h - 14, w, h))
    }
    /// All the room it takes now.
    pub fn room(&self, a: Rect) -> Rect {
        let q = self.place(a);
        let z = Rect::new(q.x - 4, q.y - 26, q.w + 12, q.h + 28);
        self.bubble(a).map_or(z, |b| z.or(Rect::new(b.x, b.y, b.w + 4, b.h + 18)))
    }
    pub fn stroke(&mut self) {
        self.tip = (self.tip + 1) % TIPS.len();
        self.says = Some((wrap(TIPS[self.tip], 230), Instant::now() + Duration::from_secs(8)));
        self.mood = Mood::Sit;
        self.until = Instant::now() + Duration::from_secs(10);
    }
    /// Whether it looks different now. `away`: nobody has touched anything for a while.
    pub fn tick(&mut self, wide: i32, away: bool) -> bool {
        let now = Instant::now();
        if now < self.next {
            return false;
        }
        self.next = now + Duration::from_millis(if self.mood == Mood::Walk { 140 } else { 500 });
        let mut new = false;
        if self.says.as_ref().is_some_and(|s| s.1 <= now) {
            self.says = None;
            new = true;
        }
        if now >= self.until {
            let roll = self.dice.roll(10);
            self.mood = if away || roll < 3 { Mood::Nap } else if roll < 7 { Mood::Walk } else { Mood::Sit };
            self.right = if self.x < 0.15 { true } else if self.x > 0.85 { false } else { self.dice.roll(2) == 0 };
            self.until = now + Duration::from_secs(match self.mood { Mood::Walk => 3, Mood::Sit => 6, Mood::Nap => 20 } + self.dice.roll(8) as u64);
            new = true;
        }
        self.step += 1;
        if self.mood == Mood::Walk {
            self.x += if self.right { 6.0 } else { -6.0 } / wide.max(200) as f32;
            if !(0.0..=1.0).contains(&self.x) {
                self.x = self.x.clamp(0.0, 1.0);
                self.right = !self.right;
            }
            return true;
        }
        new || (self.mood == Mood::Nap && self.step % 2 == 0)
    }
    pub fn draw(&self, c: &mut Canvas, a: Rect, l: &Look) {
        let q = self.place(a);
        if !self.room(a).hits(c.clip()) {
            return;
        }
        c.shade(Rect::new(q.x + 6, q.bottom() - 3, q.w - 12, 4), 0, 90);
        let frame = match self.mood { Mood::Sit => 0, Mood::Walk => 1 + self.step % 2, Mood::Nap => 3 };
        Cat::picture(c, q.x, q.y, CAT, frame, self.right);
        if self.mood == Mood::Nap {
            for i in 0..1 + (self.step / 2 % 3) as i32 {
                c.text(q.x + 6 + i * 9, q.y - 2 - i * 9, "z", l.glow);
            }
        }
        if let (Some(b), Some((lines, _))) = (self.bubble(a), &self.says) {
            c.chip_line(b, l.line, l.panel);
            let x = (q.x + q.w / 2).clamp(b.x + 10, b.right() - 14);
            for i in 0..7 {
                c.fill(Rect::new(x - 6 + i, b.bottom() - 2 + i, 13 - 2 * i, 1), l.line);
                if i < 5 {
                    c.fill(Rect::new(x - 4 + i, b.bottom() - 2 + i, 9 - 2 * i, 1), l.panel);
                }
            }
            for (i, t) in lines.iter().enumerate() {
                c.text(b.x + 12, b.y + 8 + 17 * i as i32, t, l.text);
            }
        }
    }
}

/// Files that were changed last, for Programs: the newest first.
pub fn recent() -> Vec<PathBuf> {
    fn walk(d: &Path, deep: u32, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(m) = e.metadata() else { continue };
            if name.starts_with('.') || name.ends_with(".part") || out.len() > 5000 {
                continue;
            }
            if m.is_dir() {
                if deep > 0 {
                    walk(&e.path(), deep - 1, out);
                }
            } else if let Ok(t) = m.modified() {
                out.push((t, e.path()));
            }
        }
    }
    let mut v = vec![];
    for d in ["Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos"] {
        walk(&home().join(d), 2, &mut v);
    }
    v.sort_by(|a, b| b.cmp(a));
    v.into_iter().take(24).map(|(_, p)| p).collect()
}

/// Is it evening (for the night light)?
pub fn evening() -> bool {
    let h = sys::now().hour;
    !(7..20).contains(&h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_finds_what_people_type() {
        for (q, want) in [("wifi", "Connect to Wi-Fi"), ("how do I print", "Print something"), ("deleted", "Get back something I threw away"), ("bigger text size", "Make everything larger"), ("screenshot", "Take a picture of the screen"), ("shut down", "Turn the computer off")] {
            let v = topics(q);
            assert!(v.first().is_some_and(|i| TOPICS[*i].title == want), "{}: {:?}", q, v.iter().map(|i| TOPICS[*i].title).collect::<Vec<_>>());
        }
        assert_eq!(topics("").len(), TOPICS.len());
        assert!(topics("xyzzy").is_empty());
    }

    #[test]
    fn everything_help_starts_is_there() {
        let own: Vec<&str> = crate::natives::TABLE.lines().map(|l| l.split('|').next().unwrap()).collect();
        let others = ["Trash", "Video", "Print", "USB", "Shutdown", "Lock", "Backup", "Terminal"];
        let ok = |id: &str| own.contains(&id) || others.contains(&id) || id.starts_with("Settings:");
        for t in &TOPICS {
            assert!(t.go.iter().all(|g| ok(g.1)), "{}", t.title);
            // it fits into the window
            assert!(wrap(t.text, 720 - HELP_W - 50).len() * 18 <= 470 - 98 - 60 - 36 * t.go.len().saturating_sub(1), "{}", t.title);
        }
        assert!(TASKS.iter().all(|t| ok(t.0)) && FIRST.iter().all(|t| ok(t.0)));
    }

    #[test]
    fn a_note_is_kept() {
        let f = std::env::temp_dir().join(format!("mb-note-{}.txt", std::process::id()));
        std::fs::write(&f, "2\nmilk\nbread").unwrap();
        let mut s = Sticky::new(Some(&f));
        assert_eq!((s.paper, s.dump().as_str(), s.title().as_str()), (2, "milk\nbread", "milk"));
        s.key(&Key::parse("a").unwrap());
        assert!(s.area.changed);
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn the_cat_stays_on_the_desktop() {
        let mut k = Cat::new();
        let a = Rect::new(56, 0, 584, 400);
        for i in 0..400 {
            k.next = Instant::now();
            if i % 50 == 0 {
                k.until = Instant::now();
            }
            if i % 90 == 0 {
                k.stroke();
            }
            k.tick(584, false);
            let q = k.place(a);
            assert!(q.x >= a.x && q.right() <= a.right() && q.bottom() <= a.bottom());
            k.draw(&mut Canvas::new(640, 400), a, &LOOKS[0]);
        }
        for art in [&SIT, &WALK[0], &WALK[1], &NAP] {
            assert!(art.iter().all(|r| r.len() == 16));
        }
    }

    #[test]
    fn programs_to_get_are_listed() {
        let s = Shop::with("# list\nchess|gnome-chess|org.gnome.Chess|Games|Chess|Play|3\nbad|line\n");
        assert_eq!((s.all.len(), s.cats.len()), (1, 2));
    }
}
