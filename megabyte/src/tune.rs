//! Settings of the desktop itself, one page each: a list of rows with a
//! switch, a few choices or a slider. (Colours, wallpaper and screen saver are
//! in Looks.)
use crate::gfx::{mix, text_width, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym};
use crate::look::{Look, Settings};
use crate::natives::{button, scroll_mark, Ask, Mouse, Native};
use std::collections::HashMap;
use std::path::Path;

pub enum Kind {
    /// "1" is on, "0" off.
    Switch,
    Choice(&'static [(&'static str, &'static str)]),
    /// From, to, step, and what stands after the number.
    Slider(i32, i32, i32, &'static str),
    /// Does something at once.
    Button(&'static str),
}
use Kind::*;

pub struct Row {
    pub key: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
    /// What it is until somebody changes it.
    pub usual: &'static str,
}
const fn row(key: &'static str, label: &'static str, help: &'static str, usual: &'static str, kind: Kind) -> Row {
    Row { key, label, help, kind, usual }
}

pub struct Tab {
    pub id: &'static str,
    pub title: &'static str,
    pub help: &'static str,
    pub rows: &'static [Row],
}

pub const TABS: &[Tab] = &[
    Tab { id: "Mouse", title: "Mouse and touchpad", help: "Speed, scrolling, left-handed", rows: &[
        row("speed", "Pointer speed", "How far it goes when you move the mouse", "1", Choice(&[("0", "Slow"), ("1", "Normal"), ("2", "Fast"), ("3", "Faster")])),
        row("pointer", "Pointer size", "A large one is easier to find", "1", Choice(&[("1", "Small"), ("2", "Medium"), ("3", "Large"), ("5", "Huge")])),
        row("left_hand", "Left-handed", "The left and right mouse button change places", "0", Switch),
        row("natural", "Scroll like on a phone", "The page follows your fingers", "0", Switch),
        row("wheel", "Scrolling", "How far one turn of the wheel goes", "1", Choice(&[("1", "Normal"), ("2", "Far"), ("4", "Very far")])),
        row("double", "Double click", "How much time there is for the second click", "420", Choice(&[("300", "Short"), ("420", "Normal"), ("700", "Long"), ("1000", "Very long")])),
        row("one_click", "Open with one click", "For what lies on the desktop", "0", Switch),
    ] },
    Tab { id: "Haptics", title: "Haptics", help: "Taps and clicks of a Mac's trackpad", rows: &[
        row("haptic_click", "The trackpad's click", "Lighter or firmer; Megabyte clicks for the trackpad then. Silent: only the pointer moves", "own", Choice(&[("own", "Its own"), ("light", "Light"), ("medium", "Medium"), ("firm", "Firm"), ("off", "Silent")])),
        row("haptic_soft", "Each knock is", "How the motor rounds it off (the driver's softness)", "144", Choice(&[("48", "Sharp"), ("144", "Normal"), ("224", "Soft")])),
        row("haptic_events", "Feel the desktop", "Taps for messages and mistakes, or for windows and menus, too", "some", Choice(&[("0", "Never"), ("some", "Messages"), ("all", "Everything")])),
        row("haptic_strength", "Taps and buzzes", "How strong they are", "80", Slider(10, 100, 10, "%")),
        row("haptic_rate", "A buzz", "How quickly it knocks", "25", Choice(&crate::buzz::RATES)),
        row("haptic_test", "Feel it", "A double tap, as set here", "", Button("Tap")),
    ] },
    Tab { id: "Notes", title: "Messages and tips", help: "The notes in the corner", rows: &[
        row("quiet", "Do not disturb", "Only what is important, such as an empty battery", "0", Switch),
        row("note_time", "How long they stay", "A click puts a note away at any time", "10", Choice(&[("6", "Short"), ("10", "Normal"), ("20", "Long")])),
        row("hints", "Hints for new programs", "When you open one for the first time", "1", Switch),
        row("tips", "Tip of the day", "Something new at the first login of a day", "1", Switch),
    ] },
    Tab { id: "Sounds", title: "Sounds", help: "How the desktop sounds, and when", rows: &[
        row("sounds", "Sounds of the desktop", "Music, films and your pet are not meant", "1", Switch),
        row("sound_set", "They sound like", "Listen: each choice plays something", "bells", Choice(&crate::tones::SETS)),
        row("sound_loud", "How loud", "Compared with everything else", "70", Slider(10, 100, 10, "%")),
        row("snd_start", "Start, end and lock", "When the computer starts, turns off, locks and unlocks", "1", Switch),
        row("snd_windows", "Windows and menus", "They open, close, go away and come back", "1", Switch),
        row("chime", "Messages", "Notes in the corner, questions, mistakes", "1", Switch),
        row("snd_devices", "Sticks, discs and power", "Plugged in, taken out, an empty battery, the network", "1", Switch),
        row("snd_acts", "What you do", "Screenshots, the trash, copying, how loud it is", "1", Switch),
        row("snd_games", "Games", "Won, lost, a move, a point", "1", Switch),
        row("speak_lang", "Dictation language", "The microphone key writes what you say. \"As spoken\" finds the language itself", "auto", Choice(&[("auto", "As spoken"), ("en", "English"), ("de", "German"), ("fr", "French"), ("es", "Spanish"), ("it", "Italian"), ("nl", "Dutch"), ("pt", "Portuguese")])),
    ] },
    Tab { id: "Plugged", title: "Sticks and discs", help: "What happens when you plug one in", rows: &[
        row("plug", "A stick or memory card", "Programs on it are never started by themselves", "open", Choice(&[("open", "Open it"), ("ask", "Ask me"), ("nothing", "Nothing")])),
        row("disc", "A CD or DVD", "Music and films play, others are opened", "play", Choice(&[("play", "Play it"), ("ask", "Ask me"), ("nothing", "Nothing")])),
    ] },
    Tab { id: "Language", title: "Language", help: "English or German", rows: &[
        row("language", "Language", "The words of the desktop, and of the programs that have them in German", "", Choice(&[("en", "English"), ("de", "Deutsch")])),
    ] },
    Tab { id: "Clock", title: "Clock and calendar", help: "12 or 24 hours, first weekday", rows: &[
        row("clock12", "The clock", "In the dock, on the lock screen and in the screen saver", "0", Choice(&[("0", "24 hours"), ("1", "12 hours")])),
        row("seconds", "Seconds in the dock", "Time you can watch", "0", Switch),
        row("week", "The week begins on", "In the calendar next to the clock", "1", Choice(&[("1", "Monday"), ("0", "Sunday")])),
    ] },
    Tab { id: "Night", title: "Night light", help: "Warmer colours for tired eyes", rows: &[
        row("night", "Night light", "Takes blue light out of the picture", "0", Choice(&[("0", "Off"), ("evening", "Evenings"), ("1", "Always")])),
        row("warmth", "How warm", "See for yourself: switch it on first", "2", Choice(&[("1", "A little"), ("2", "Warm"), ("3", "Very warm")])),
        row("night_from", "Evening begins at", "", "20", Slider(16, 23, 1, ":00")),
        row("night_to", "and ends at", "", "7", Slider(4, 10, 1, ":00")),
    ] },
    Tab { id: "Desk", title: "Desktop and windows", help: "Icons, a changing wallpaper, windows", rows: &[
        row("desk_icons", "My files, Trash and Help", "Their pictures on the desktop", "1", Switch),
        row("shuffle", "Change the wallpaper by itself", "Another one of the scenes", "0", Choice(&[("0", "Never"), ("day", "Daily"), ("hour", "Hourly"), ("ten", "10 min")])),
        row("living_sky", "Weather in the living valley", "The wallpaper Living valley: as outside, or as you like it", "auto", Choice(&[("auto", "As outside"), ("sun", "Sun"), ("rain", "Rain"), ("snow", "Snow"), ("fog", "Fog")])),
        row("rewind", "Keep versions of my files", "For Rewind: Documents, Desktop and Pictures, once an hour", "1", Switch),
        row("x_size", "Programs for other desktops", "How large X programs are drawn, such as Claude, GIMP, LibreOffice and the Browser. Windows opened after the change", "100", Choice(&[("50", "50%"), ("75", "75%"), ("100", "100%"), ("125", "125%"), ("150", "150%"), ("200", "200%")])),
        row("x_sharp", "Sharp X programs", "In all the pixels of a large screen. Off: in the desktop's pixels, if a program is slow", "1", Switch),
        row("notch_show", "Show the notch", "A Mac's screen: off, a black band across the top, as high as the notch, and everything below it", "1", Switch),
        row("drag_full", "Show window contents while moving", "Off: only an outline moves, and the window follows when you let go", "1", Switch),
        row("motion", "Motion", "Windows grow out of the dock and go back into it", "1", Switch),
        row("snap", "Windows fill the edge", "Dragged to a side, a window fills that half of the screen", "1", Switch),
        row("clips", "Remember what I copied", "Logo key and V shows the last 30. Only until you log out", "1", Switch),
        row("shadows", "Shadows", "Under windows and menus", "1", Switch),
        row("start_here", "Start here in Programs", "The first group of the Programs menu: everyday tasks, one click each", "1", Switch),
        row("first", "Programs opens with", "", "start", Choice(&[("start", "Start here"), ("all", "All programs")])),
        row("recent", "Recent files in Programs", "What you worked on lately", "1", Switch),
    ] },
    Tab { id: "Glass", title: "Glass", help: "See-through dock, menus, windows", rows: &[
        row("glass", "Glass", "What lies behind shines through. It needs a computer that is not too slow", "0", Choice(&[("0", "Off"), ("bars", "Dock and menus"), ("all", "Windows, too")])),
        row("glass_clear", "How clear", "0%: nothing is seen through it. Text can always be read", "65", Slider(0, 100, 5, "%")),
        row("glass_depth", "3D effect", "How thick the glass is: light on its edges, which bend what is behind", "60", Slider(0, 100, 5, "%")),
        row("glass_frost", "Frosted", "0%: as clear as a window", "50", Slider(0, 100, 10, "%")),
    ] },
    Tab { id: "Dock", title: "Dock", help: "Where it is and what it says", rows: &[
        row("dock", "The dock is", "", "left", Choice(&[("left", "Left"), ("bottom", "Bottom"), ("right", "Right"), ("top", "Top")])),
        row("spaces", "Four desktops", "The squares near the clock: room for more windows", "1", Switch),
        row("dock_tips", "Explain what is there", "When the pointer rests on something", "1", Switch),
        row("dock_reset", "The usual programs", "Puts back the ones the dock had at first", "", Button("Put back")),
    ] },
    Tab { id: "Keys", title: "Typing", help: "How soon a held key repeats", rows: &[
        row("key_delay", "A held key repeats after", "Longer helps if letters come twice", "400", Choice(&[("250", "Soon"), ("400", "Normal"), ("700", "Late"), ("1200", "Very late")])),
        row("key_rate", "and then", "", "33", Choice(&[("60", "Slowly"), ("33", "Normal"), ("18", "Fast")])),
    ] },
    Tab { id: "Extend", title: "Extend Notch", help: "Music, Focus, a shelf at the notch", rows: &[
        row("extend", "Extend Notch", "Point at the notch (or the top of the screen): what plays, the next appointment, a shelf for files, Focus", "1", Switch),
        row("extend_hud", "Volume and brightness", "Shown at the notch, not as a note in the corner", "1", Switch),
        row("extend_focus", "Focus lasts", "Do not disturb is on while it runs", "25", Choice(&[("15", "15 min"), ("25", "25"), ("45", "45"), ("60", "1 hour")])),
        row("extend_privacy", "Camera and microphone", "A green or an orange dot while one of them is used", "1", Switch),
    ] },
    Tab { id: "Monitors", title: "Two screens", help: "A second monitor or a television", rows: &[
        row("screens", "With a second one", "Plug it in: it is used at once", "extend", Choice(&[("extend", "Side by side"), ("mirror", "The same on both"), ("one", "Only one")])),
        row("screens_side", "The second one stands", "Side by side: where it is on your desk", "right", Choice(&[("right", "Right"), ("left", "Left")])),
    ] },
    Tab { id: "Light", title: "Brightness", help: "The screen of a laptop", rows: &[
        row("light", "Brightness", "0 is the darkest it goes and still on; the brightness keys go on to off", "", Slider(0, 100, 5, "%")),
    ] },
    Tab { id: "Off", title: "Screen off", help: "When the computer is left alone", rows: &[
        row("screen_off", "Turn the screen off after", "Not while a film plays here. Music goes on", "10", Choice(&[("0", "Never"), ("2", "2 min"), ("5", "5"), ("10", "10"), ("15", "15"), ("30", "30"), ("60", "1 hour")])),
        row("screen_off_lock", "Lock it then", "Your password brings it back", "1", Switch),
    ] },
    Tab { id: "Reset", title: "Start afresh", help: "Everything as it was at first", rows: &[
        row("reset", "All settings of the desktop", "Colours, wallpaper, dock, mouse and so on. Your files stay as they are.", "", Button("As at first")),
        row("again", "The first look around", "Welcome, once more", "", Button("Show it")),
        row("hints_again", "Hints for new programs", "Show all of them again", "", Button("Again")),
    ] },
];

/// Pages that are not only rows: the desktop pet and one's picture.
pub fn page(id: &str, s: &Settings) -> Option<Box<dyn Native>> {
    Some(match id {
        "Pet" => Box::new(crate::pets::PetPage::new(s)),
        "Face" => Box::new(crate::face::FacePage::new()),
        _ => Box::new(Tune::new(id, s)?),
    })
}

/// The light edition's own: no motion, no shadows, no sharp X programs.
const LIGHT_USUAL: [(&str, &str); 5] = [("motion", "0"), ("shadows", "0"), ("x_sharp", "0"), ("drag_full", "0"), ("extend_privacy", "0")];

/// What a setting is when nobody changed it.
pub fn usual(key: &str) -> &'static str {
    // (the language the computer was set up with)
    if key == "language" {
        return crate::words::system_language();
    }
    // (on a slow computer what costs much is off until it is asked for)
    if crate::look::light() {
        if let Some((_, v)) = LIGHT_USUAL.iter().find(|(k, _)| *k == key) {
            return v;
        }
    }
    TABS.iter().flat_map(|t| t.rows).find(|r| r.key == key).map_or("", |r| r.usual)
}

/// The brightness of a laptop's screen in percent, if it has one.
pub fn light() -> Option<i32> {
    let d = std::fs::read_dir("/sys/class/backlight").ok()?.flatten().next()?.path();
    let n = |f: &str| std::fs::read_to_string(d.join(f)).ok()?.trim().parse::<i64>().ok();
    Some((n("brightness")? * 100 / n("max_brightness")?.max(1)) as i32)
}

/// The light under the keys in percent, if there is one.
pub fn key_light() -> Option<i32> {
    let d = std::fs::read_dir("/sys/class/leds").ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains("kbd_backlight")))?;
    let n = |f: &str| std::fs::read_to_string(d.join(f)).ok()?.trim().parse::<i64>().ok();
    Some((n("brightness")? * 100 / n("max_brightness")?.max(1)) as i32)
}

pub struct Tune {
    tab: &'static Tab,
    s: HashMap<&'static str, String>,
    /// Each row's place, and those of what can be clicked in it.
    spots: Vec<(usize, Vec<Rect>)>,
    top: i32,
    high: i32,
    drag: Option<usize>,
    sel: usize,
    asks: Vec<Ask>,
}
const HEAD: i32 = 66;

impl Tune {
    pub fn new(page: &str, s: &Settings) -> Option<Tune> {
        let tab = TABS.iter().find(|t| t.id == page)?;
        let mut v: HashMap<&'static str, String> = tab.rows.iter().map(|r| (r.key, s.get(r.key, usual(r.key)))).collect();
        if page == "Light" {
            v.insert("light", light().unwrap_or(100).to_string());
        }
        Some(Tune { tab, s: v, spots: vec![], top: 0, high: 0, drag: None, sel: 0, asks: vec![] })
    }
    fn set(&mut self, i: usize, v: String) {
        let k = self.tab.rows[i].key;
        if self.s[k] != v {
            self.s.insert(k, v.clone());
            self.asks.push(Ask::Set(k, v));
        }
    }
    /// Left and right (or a click on the switch): the next value.
    fn step(&mut self, i: usize, by: i32) {
        let r = &self.tab.rows[i];
        let now = self.s[r.key].clone();
        match &r.kind {
            Switch => self.set(i, if now == "1" { "0" } else { "1" }.into()),
            Choice(v) => {
                let at = v.iter().position(|x| x.0 == now).unwrap_or(0) as i32;
                self.set(i, v[(at + by).clamp(0, v.len() as i32 - 1) as usize].0.into());
            }
            Slider(a, b, s, _) => {
                let n = (now.parse::<i32>().unwrap_or(*a) + by * s).clamp(*a, *b);
                self.set(i, n.to_string());
            }
            Button(_) => self.asks.push(Ask::Set(r.key, "1".into())),
        }
    }
    fn slide(&mut self, i: usize, x: i32) {
        if let (Slider(a, b, s, _), Some(r)) = (&self.tab.rows[i].kind, self.spots.iter().find(|p| p.0 == i).and_then(|p| p.1.first())) {
            let n = a + ((x - r.x - 8) * (b - a) + (r.w - 16) / 2) / (r.w - 16).max(1);
            let n = ((n - a + s / 2) / s * s + a).clamp(*a, *b);
            self.set(i, n.to_string());
        }
    }
}

/// The head of a page of Settings, with the way back.
pub fn head(c: &mut Canvas, r: Rect, l: &Look, icon: &str, title: &str, help: &str) {
    let band = mix(l.panel, l.accent, 26);
    c.fill(Rect::new(r.x, r.y, r.w, HEAD), band);
    c.fill(Rect::new(r.x, r.y + HEAD, r.w, 1), mix(band, l.accent, 90));
    let q = Rect::new(r.x + 16, r.y + 17, 32, 32);
    button(c, q, "", l, false);
    for i in 0..6 {
        c.fill(Rect::new(q.x + 12 + i, q.y + 15 - i, 2, 2), l.text);
        c.fill(Rect::new(q.x + 12 + i, q.y + 15 + i, 2, 2), l.text);
    }
    let t = Rect::new(r.x + 60, r.y + 11, 44, 44);
    c.chip(t, mix(l.panel, l.accent, 80));
    icons::draw(c, t.x + 6, t.y + 6, 2, icon, "", "system");
    c.text_big(r.x + 118, r.y + 7, title, l.text, if text_width(title) * 2 < r.w - 130 { 2 } else { 1 });
    c.text_fit(r.x + 119, r.y + 43, r.w - 130, help, mix(l.text, band, 90));
}

impl Native for Tune {
    fn title(&self) -> String {
        self.tab.title.into()
    }
    fn size(&self) -> (i32, i32) {
        (780, 520)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let b = Rect::new(r.x, r.y + HEAD, r.w, (r.h - HEAD).max(0));
        self.spots.clear();
        let old = c.push_clip(b);
        let mut y = b.y + 12 - self.top;
        for (i, row) in self.tab.rows.iter().enumerate() {
            // choices go below the words where there is no room beside them
            let wide = match &row.kind {
                Choice(v) => v.iter().map(|(_, t)| text_width(t) + 30).sum::<i32>(),
                Slider(..) => 260,
                _ => 130,
            };
            let below = r.w - 80 - wide < 200;
            let h = if below { 92 } else { 58 };
            let q = Rect::new(r.x + 14, y, r.w - 36, h);
            c.chip(q, if i == self.sel { mix(l.panel, l.accent, 130) } else { mix(l.panel, l.text, 40) });
            c.chip_in(q, 1, mix(l.panel, l.text, 14));
            let two = !row.help.is_empty();
            let room = q.w - 36 - if below { 0 } else { wide };
            c.text_fit(q.x + 16, q.y + if two { 11 } else { 21 }, room, row.label, l.text);
            if two {
                c.text_fit(q.x + 16, q.y + 30, room, row.help, l.dim);
            }
            let line = Rect::new(q.x + 16, q.y + if below { 54 } else { (h - 30) / 2 }, q.w - 30, 30);
            let now = &self.s[row.key];
            let mut at = vec![];
            match &row.kind {
                Switch => {
                    let on = now == "1";
                    let k = Rect::new(line.right() - 46, line.y + 4, 44, 22);
                    c.round(k, 10, if on { l.accent } else { mix(l.panel, l.text, 80) });
                    c.round(Rect::new(if on { k.right() - 20 } else { k.x + 2 }, k.y + 2, 18, 18), 8, if on { l.on_accent } else { l.panel });
                    at.push(q);
                }
                Choice(v) => {
                    let mut x = if below { line.x } else { line.right() - wide + 4 };
                    for (id, t) in v.iter() {
                        let k = Rect::new(x, line.y, text_width(t) + 26, 30);
                        button(c, k, t, l, id == now);
                        x += k.w + 4;
                        at.push(k);
                    }
                }
                Slider(a, b, _, unit) => {
                    let n = now.parse::<i32>().unwrap_or(*a);
                    let k = Rect::new(line.right() - 256, line.y, 190, 30);
                    let t = Rect::new(k.x + 8, k.y + 12, k.w - 16, 6);
                    c.round(t, 2, mix(l.panel, l.text, 80));
                    let x = t.w * (n - a) / (b - a).max(1);
                    c.round(Rect::new(t.x, t.y, x, t.h), 2, l.accent);
                    c.round(Rect::new(t.x + x - 8, t.y - 6, 18, 18), 8, l.accent);
                    c.text(k.right() + 10, k.y + 7, &format!("{}{}", n, unit), l.text);
                    at.push(k);
                }
                Button(t) => {
                    let w = text_width(t) + 34;
                    let k = Rect::new(line.right() - w, line.y, w, 30);
                    button(c, k, t, l, false);
                    at.push(k);
                }
            }
            self.spots.push((i, at.into_iter().map(|k| k.shift(-r.x, -r.y)).collect()));
            y += h + 8;
        }
        self.high = y + self.top - b.y + 6;
        c.set_clip(old);
        scroll_mark(c, Rect::new(r.right() - 11, b.y + 6, 7, b.h - 12), self.top, b.h, self.high, l);
        // (over what is scrolled)
        head(c, r, l, &format!("Settings:{}", self.tab.id), self.tab.title, self.tab.help);
    }
    fn key(&mut self, k: &Key) -> bool {
        let n = self.tab.rows.len();
        match k.sym {
            Sym::Up => self.sel = self.sel.saturating_sub(1),
            Sym::Down | Sym::Tab => self.sel = (self.sel + 1).min(n - 1),
            Sym::Left => self.step(self.sel, -1),
            Sym::Right | Sym::Char(' ') | Sym::Enter => self.step(self.sel, 1),
            Sym::Esc | Sym::Backspace => self.asks.push(Ask::Close),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        match m {
            Mouse::Wheel(n) => self.top = (self.top + n * 12).clamp(0, (self.high - (r.h - HEAD)).max(0)),
            Mouse::Up(_) => self.drag = None,
            Mouse::Move => match self.drag {
                Some(i) => self.slide(i, x),
                None => return false,
            },
            Mouse::Down(1) | Mouse::Double if y < HEAD => {
                if x < 56 {
                    self.asks.push(Ask::Close);
                }
            }
            Mouse::Down(1) | Mouse::Double => {
                let Some((i, k)) = self.spots.iter().find_map(|(i, v)| v.iter().position(|q| q.contains(x, y)).map(|k| (*i, k))) else { return false };
                self.sel = i;
                match &self.tab.rows[i].kind {
                    Choice(v) => self.set(i, v[k].0.into()),
                    Slider(..) => {
                        self.drag = Some(i);
                        self.slide(i, x);
                    }
                    _ => self.step(i, 1),
                }
            }
            _ => return false,
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn open(&mut self, _: &Path) -> bool {
        true
    }
    fn dump(&self) -> String {
        self.tab.rows.iter().map(|r| format!("{} {}", r.label, self.s[r.key])).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::LOOKS;

    #[test]
    fn every_page_can_be_used() {
        for t in TABS {
            let mut p = Tune::new(t.id, &Settings::load()).unwrap();
            for w in [780, 420, 60] {
                p.draw(&mut Canvas::new(w, 520), Rect::new(0, 0, w, 520), &LOOKS[0]);
            }
            p.draw(&mut Canvas::new(780, 520), Rect::new(0, 0, 780, 520), &LOOKS[0]);
            for (i, at) in p.spots.iter().map(|s| (s.0, s.1.clone())).collect::<Vec<_>>() {
                let q = at.last().unwrap();
                p.s.insert(t.rows[i].key, "?".into());
                p.mouse(Mouse::Down(1), q.right() - 12, q.y + 8, Rect::new(0, 0, 780, 520));
                assert!(p.asks().iter().any(|a| matches!(a, Ask::Set(k, _) if *k == t.rows[i].key)), "{}", t.rows[i].key);
            }
        }
        assert_eq!(usual("double"), "420");
    }
}
