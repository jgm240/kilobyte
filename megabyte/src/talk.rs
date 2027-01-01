//! Talking to others: the Messenger of this network, chat rooms (IRC) and
//! email. py/megaback.py does the network's side.
use crate::apps::{answered, asking, draw_tools, tool_at, Asking};
use crate::edit::{Area, Field};
use crate::gfx::{mix, text_width, wrap, Canvas, Color, Rect};
use crate::json::{quote, Json};
use crate::keys::{Key, Sym, CTRL, SHIFT};
use crate::look::{home, kilobyte_setting, Look, ACCENTS};
use crate::natives::{button, scroll_mark, well, Ask, Mouse, Native};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

// --- the helper on the other side ---------------------------------------------------------
pub struct Back {
    child: Option<Child>,
    to: Option<ChildStdin>,
    from: Receiver<Json>,
}

impl Back {
    pub fn start(args: &[&str]) -> Option<Back> {
        let mut child = Command::new("python3").arg("/usr/lib/kilobyte/py/megaback.py").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let (to, out) = (child.stdin.take(), child.stdout.take()?);
        let (tx, from) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(j) = Json::parse(&l) {
                    if tx.send(j).is_err() {
                        break;
                    }
                }
            }
        });
        Some(Back { child: Some(child), to, from })
    }
    /// `more` is JSON, beginning with a comma: , "a": 1
    pub fn say(&mut self, what: &str, more: &str) {
        if let Some(t) = &mut self.to {
            let _ = writeln!(t, r#"{{"do": "{}"{}}}"#, what, more);
        }
    }
    pub fn news(&mut self) -> Option<Json> {
        self.from.try_recv().ok()
    }
}

impl Drop for Back {
    fn drop(&mut self) {
        // (the end of its input is the end: it says goodbye itself)
        self.to = None;
        let Some(mut child) = self.child.take() else { return };
        std::thread::spawn(move || {
            for _ in 0..40 {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

// --- a conversation -----------------------------------------------------------------------
#[derive(Clone, Default)]
struct Line {
    time: String,
    who: String,
    text: String,
    mine: bool,
    act: bool,
    /// One's own name is in it.
    me: bool,
}
#[derive(Default)]
struct Room {
    lines: Vec<Line>,
    names: Vec<String>,
    topic: String,
    unread: bool,
    up: i32,
}

fn name_colour(who: &str, l: &Look) -> Color {
    let n = who.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let c = ACCENTS[(n % 11) as usize];
    if crate::gfx::luma(l.well) > 128 { mix(c, 0, 90) } else { mix(c, 0xffffff, 50) }
}

impl Room {
    fn add(&mut self, line: Line) {
        self.lines.push(line);
        if self.lines.len() > 1000 {
            self.lines.remove(0);
        }
    }
    /// Bubbles; the newest at the bottom.
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        well(c, r, l);
        let i = r.inset(6);
        let old = c.push_clip(i);
        let most = (i.w * 3 / 4).max(80);
        let mut y = i.bottom() - 4 + self.up;
        let mut all = 0;
        for (k, m) in self.lines.iter().enumerate().rev() {
            let t = if m.act { format!("* {} {}", m.who, m.text) } else { m.text.clone() };
            let v = wrap(&t, most - 24);
            // (the same one again, right after: no name)
            let named = !m.mine && !m.act && !m.who.is_empty() && !(k > 0 && self.lines[k - 1].who == m.who && !self.lines[k - 1].act);
            let h = v.len() as i32 * 17 + 10 + if named { 17 } else { 0 };
            all += h + 5;
            y -= h + 5;
            if y > i.bottom() || y + h < i.y {
                continue;
            }
            let w = v.iter().map(|t| text_width(t)).max().unwrap_or(0).max(if named { text_width(&m.who) } else { 0 }) + 22;
            let x = if m.mine { i.right() - w - 6 } else { i.x + 2 };
            let b = Rect::new(x, y, w, h);
            let quiet = m.who.is_empty() || m.act;
            let (face, ink) = if quiet { (l.well, l.dim) } else if m.mine { (l.accent, l.on_accent) } else if m.me { (mix(l.panel, l.accent, 90), l.text) } else { (l.panel, l.text) };
            c.chip(b, face);
            let mut ty = y + 5;
            if named {
                crate::words::raw(|| c.text(x + 11, ty, &m.who, name_colour(&m.who, l)));
                ty += 17;
            }
            for t in &v {
                c.text(x + 11, ty, t, ink);
                ty += 17;
            }
            if !m.time.is_empty() && !quiet {
                let tw = text_width(&m.time);
                c.text(if m.mine { x - tw - 8 } else { x + w + 8 }, y + h - 21, &m.time, mix(l.well, l.dim, 150));
            }
        }
        c.set_clip(old);
        self.up = self.up.clamp(0, (all - i.h + 10).max(0));
        scroll_mark(c, Rect::new(r.right() - 8, i.y, 5, i.h), (all - i.h - self.up).max(0), i.h, all, l);
    }
}

/// A list at the left: who, a mark for news, chosen.
fn side(c: &mut Canvas, r: Rect, v: &[(String, String, bool, bool)], l: &Look) {
    well(c, r, l);
    let i = r.inset(4);
    let old = c.push_clip(i);
    for (k, (name, sub, news, on)) in v.iter().enumerate() {
        let q = Rect::new(i.x, i.y + k as i32 * 34, i.w, 33);
        if *on {
            c.chip(q, l.accent);
        }
        let ink = if *on { l.on_accent } else { l.text };
        crate::words::raw(|| c.text_fit(q.x + 8, q.y + if sub.is_empty() { 9 } else { 1 }, q.w - 24, name, ink));
        c.text_fit(q.x + 8, q.y + 16, q.w - 24, sub, if *on { ink } else { l.dim });
        if *news && !*on {
            c.fill(Rect::new(q.right() - 12, q.y + 13, 7, 7), l.accent);
        }
    }
    c.set_clip(old);
}
fn side_at(r: Rect, x: i32, y: i32) -> Option<usize> {
    r.inset(4).contains(x, y).then(|| ((y - r.y - 4) / 34) as usize)
}

fn text_of(j: &Json, k: &str) -> String {
    j.get(k).text()
}
fn yes(j: &Json, k: &str) -> bool {
    j.get(k) == &Json::Bool(true)
}
fn list(j: &Json, k: &str) -> Vec<Json> {
    if let Json::List(v) = j.get(k) { v.clone() } else { vec![] }
}

// --- Messenger ----------------------------------------------------------------------------------
pub struct Messenger {
    back: Option<Back>,
    people: Vec<(String, String, String)>,
    rooms: BTreeMap<String, Room>,
    to: String,
    field: Field,
    me: String,
    said: String,
    ask: Option<Asking>,
    offers: Vec<(i64, String)>,
    asks: Vec<Ask>,
}
const TALK_TOOLS: [&str; 2] = ["Send a file…", "My name…"];
const SIDE: i32 = 170;

impl Messenger {
    pub fn new() -> Messenger {
        let back = Back::start(&["messenger"]);
        let mut m = Messenger {
            said: if back.is_some() { "Looking for other Megabyte and Kilobyte computers here…" } else { "Python is needed for this." }.into(),
            back,
            people: vec![("*".into(), "Everyone here".into(), String::new())],
            rooms: BTreeMap::new(),
            to: "*".into(),
            field: Field::default(),
            me: String::new(),
            ask: None,
            offers: vec![],
            asks: vec![],
        };
        m.choose("*".into());
        m
    }
    fn say(&mut self, what: &str, more: &str) {
        if let Some(b) = &mut self.back {
            b.say(what, more);
        }
    }
    fn choose(&mut self, id: String) {
        if !self.rooms.contains_key(&id) {
            self.say("history", &format!(r#", "to": {}"#, quote(&id)));
        }
        self.rooms.entry(id.clone()).or_default().unread = false;
        self.to = id;
    }
    fn news(&mut self, j: Json) {
        match text_of(&j, "is").as_str() {
            "me" => self.me = text_of(&j, "name"),
            "people" => {
                self.people = list(&j, "list").iter().map(|p| (text_of(p, "id"), text_of(p, "name"), text_of(p, "host"))).collect();
                let n = self.people.len().saturating_sub(1);
                self.said = match n { 0 => "Nobody else has Messenger open on this network yet.".into(), 1 => "1 person is here.".into(), n => format!("{} people are here.", n) };
                if !self.people.iter().any(|p| p.0 == self.to) {
                    self.choose("*".into());
                }
            }
            "history" => {
                let old: Vec<Line> = list(&j, "list").iter().map(|l| {
                    let v = l.texts();
                    let at = |i: usize| v.get(i).cloned().unwrap_or_default();
                    Line { time: at(0).split(' ').next_back().unwrap_or("").into(), mine: at(1) == self.me, who: at(1), text: at(2), ..Default::default() }
                }).collect();
                self.rooms.entry(text_of(&j, "to")).or_default().lines.splice(0..0, old);
            }
            "msg" => {
                let (to, who, text, mine) = (text_of(&j, "to"), text_of(&j, "who"), text_of(&j, "text"), yes(&j, "mine"));
                if !self.rooms.contains_key(&to) {
                    // (what is in the file has this one already)
                    self.say("history", &format!(r#", "to": {}"#, quote(&to)));
                    self.rooms.insert(to.clone(), Room::default());
                } else {
                    self.rooms.entry(to.clone()).or_default().add(Line { time: text_of(&j, "time"), who: who.clone(), text: text.clone(), mine, ..Default::default() });
                }
                if to != self.to {
                    self.rooms.entry(to).or_default().unread = true;
                }
                if !mine {
                    self.asks.push(Ask::Tell(format!("Message from {}", who), text));
                }
            }
            "offer" => {
                let t = format!("{} wants to send you {} ({}).\\n\\nTake it? It goes to Documents/Received.", text_of(&j, "who"), text_of(&j, "name"), crate::natives::size_text(j.get("size").int().max(0) as u64));
                self.asks.push(Ask::Tell("Messenger".into(), format!("{} wants to send you a file", text_of(&j, "who"))));
                self.offers.push((j.get("n").int(), t));
            }
            _ => self.said = text_of(&j, "text"),
        }
        if self.ask.is_none() {
            if let Some((_, t)) = self.offers.first() {
                self.ask = asking("offer", &["--title", "A file for you", "--yes-label", "Take it", "--no-label", "No, thanks", "--yesno", t, "0", "0"]);
            }
        }
    }
    fn answers(&mut self) {
        let Some((what, code, text)) = answered(&mut self.ask) else { return };
        match (what, code) {
            ("offer", _) if !self.offers.is_empty() => {
                let (n, _) = self.offers.remove(0);
                self.say("answer", &format!(r#", "n": {}, "yes": {}"#, n, code == 0));
            }
            ("name", 0) if !text.trim().is_empty() => self.say("name", &format!(r#", "name": {}"#, quote(text.trim()))),
            ("file", 0) => {
                let to = self.to.clone();
                self.say("file", &format!(r#", "to": {}, "path": {}"#, quote(&to), quote(&text)));
            }
            _ => {}
        }
    }
    fn parts(r: Rect) -> (Rect, Rect, Rect) {
        (Rect::new(10, 42, SIDE, r.h - 42 - 34), Rect::new(SIDE + 18, 42, r.w - SIDE - 28, r.h - 42 - 74), Rect::new(SIDE + 18, r.h - 66, r.w - SIDE - 28 - 78, 32))
    }
    fn send(&mut self) {
        let t = self.field.get();
        if !t.trim().is_empty() {
            let to = self.to.clone();
            self.say("text", &format!(r#", "to": {}, "text": {}"#, quote(&to), quote(t.trim())));
            self.field = Field::default();
            self.rooms.entry(to).or_default().up = 0;
        }
    }
    fn tool(&mut self, i: usize) {
        if i == 1 {
            self.ask = asking("name", &["--title", "Your name", "--inputbox", "How others see you:", "0", "0", &self.me.clone()]);
        } else if self.to == "*" {
            self.said = "Choose one person to send a file to.".into();
        } else {
            self.ask = asking("file", &["--title", "Send a file", "--ok-label", "Send", "--fselect", &format!("{}/", home().join("Documents").display()), "0", "0"]);
        }
    }
}

impl Native for Messenger {
    fn title(&self) -> String {
        "Messenger".into()
    }
    fn size(&self) -> (i32, i32) {
        (680, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        draw_tools(c, r, &TALK_TOOLS, 8, l, |_| false);
        c.text(r.x + SIDE + 60, r.y + 14, &format!("You are {}", if self.me.is_empty() { "…" } else { &self.me }), l.dim);
        let (a, b, f) = Messenger::parts(r);
        let v: Vec<_> = self.people.iter().map(|p| (p.1.clone(), p.2.clone(), self.rooms.get(&p.0).is_some_and(|r| r.unread), p.0 == self.to)).collect();
        side(c, a.shift(r.x, r.y), &v, l);
        if let Some(room) = self.rooms.get_mut(&self.to) {
            room.draw(c, b.shift(r.x, r.y), l);
        }
        self.field.draw(c, f.shift(r.x, r.y), l, self.ask.is_none());
        button(c, Rect::new(r.x + f.right() + 8, r.y + f.y, 70, 32), "Send", l, true);
        c.text_fit(r.x + 12, r.bottom() - 25, r.w - 24, &self.said, l.dim);
        if let Some(a) = &mut self.ask {
            a.form.draw(c, r, l);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.key(k);
            self.answers();
            return used;
        }
        let at = self.people.iter().position(|p| p.0 == self.to).unwrap_or(0);
        match k.sym {
            Sym::Enter => self.send(),
            Sym::Up | Sym::Down => {
                let n = self.people.len().max(1);
                let id = self.people[(at + if k.sym == Sym::Up { n - 1 } else { 1 }) % n].0.clone();
                self.choose(id);
            }
            Sym::PageUp | Sym::PageDown => {
                if let Some(r) = self.rooms.get_mut(&self.to) {
                    r.up += if k.sym == Sym::PageUp { 120 } else { -120 };
                }
            }
            _ => return self.field.key(k),
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.answers();
            return used;
        }
        let (a, _, f) = Messenger::parts(r);
        match m {
            Mouse::Wheel(n) => {
                if let Some(r) = self.rooms.get_mut(&self.to) {
                    r.up -= n * 17;
                }
            }
            Mouse::Down(1) | Mouse::Double => {
                if let Some(i) = tool_at(&TALK_TOOLS, 8, x, y) {
                    self.tool(i);
                } else if let Some(p) = side_at(a, x, y).and_then(|i| self.people.get(i)) {
                    self.choose(p.0.clone());
                } else if f.contains(x, y) {
                    self.field.click(x - f.x, f.w);
                } else if y >= f.y && y < f.bottom() && x > f.right() {
                    self.send();
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        let mut again = false;
        while let Some(j) = self.back.as_mut().and_then(Back::news) {
            self.news(j);
            again = true;
        }
        again
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn paste(&mut self, t: &str) -> bool {
        match &mut self.ask {
            Some(a) => a.form.paste(t),
            None => {
                self.field.insert(&t.replace('\n', " "));
                true
            }
        }
    }
    fn dump(&self) -> String {
        format!("{} {:?} {}\n{}", self.me, self.people.iter().map(|p| &p.1).collect::<Vec<_>>(), self.said, self.rooms.get(&self.to).map_or(String::new(), |r| r.lines.iter().map(|l| format!("{}: {}\n", l.who, l.text)).collect()))
    }
}

// --- chat rooms ---------------------------------------------------------------------------------
const NETS: [(&str, &str, &str, &str); 4] = [
    ("libera", "Libera.Chat", "irc.libera.chat", "##chat"),
    ("oftc", "OFTC", "irc.oftc.net", "#debian"),
    ("efnet", "EFnet", "irc.efnet.org", "#linux"),
    ("other", "Another", "", "#chat"),
];
pub struct Rooms {
    back: Option<Back>,
    net: usize,
    /// Server, room, name: typed before it begins.
    form: [Field; 3],
    at: usize,
    rooms: BTreeMap<String, Room>,
    to: String,
    field: Field,
    nick: String,
    said: String,
    asks: Vec<Ask>,
}

impl Rooms {
    pub fn new() -> Rooms {
        let net = kilobyte_setting("chat.net").and_then(|n| NETS.iter().position(|k| k.0 == n)).unwrap_or(0);
        let mut c = Rooms { back: None, net, form: Default::default(), at: 1, rooms: BTreeMap::new(), to: String::new(), field: Field::default(), nick: String::new(), said: "Rooms full of people, about everything. No account is needed.".into(), asks: vec![] };
        let user = std::env::var("USER").unwrap_or("guest".into());
        let nick = kilobyte_setting("chat.nick").filter(|n| !n.is_empty()).unwrap_or_else(|| format!("{}_{}", user, 100 + std::process::id() % 900));
        c.form[2] = Field::new(&nick);
        c.choose_net(net);
        c
    }
    fn choose_net(&mut self, n: usize) {
        let (id, _, host, room) = NETS[n];
        self.net = n;
        self.form[0] = Field::new(&if host.is_empty() { kilobyte_setting("chat.host").unwrap_or_default() } else { host.into() });
        self.form[1] = Field::new(&kilobyte_setting(&format!("chat.room.{}", id)).filter(|r| !r.is_empty()).unwrap_or(room.into()));
        self.form.iter_mut().for_each(|f| f.all = false);
    }
    fn begin(&mut self) {
        let [host, room, nick] = [0, 1, 2].map(|i| self.form[i].get().trim().replace(' ', "_"));
        if host.is_empty() || nick.is_empty() || host.starts_with('-') {
            self.said = "A server and a name are needed.".into();
            return;
        }
        let room = if room.starts_with(['#', '&']) { room } else { format!("#{}", room) };
        let id = NETS[self.net].0;
        let dir = std::env::var_os("XDG_CONFIG_HOME").map_or(home().join(".config"), PathBuf::from).join("kilobyte");
        let _ = std::fs::create_dir_all(&dir);
        for (f, t) in [("chat.net".to_string(), id), (format!("chat.room.{}", id), room.as_str()), ("chat.nick".into(), nick.as_str())].into_iter().chain((id == "other").then_some(("chat.host".to_string(), host.as_str()))) {
            let _ = std::fs::write(dir.join(f), format!("{}\n", t));
        }
        // (host:port; "plain" is for tests on this computer)
        let (h, p) = host.split_once(':').unwrap_or((&host, "6697"));
        let plain = h == "localhost";
        let mut args = vec!["irc", h, p, nick.as_str(), room.as_str()];
        if plain {
            args.push("plain");
        }
        self.back = Back::start(&args);
        self.nick = nick.clone();
        self.said = format!("Calling {}…", h);
        self.rooms.clear();
        self.rooms.insert(String::new(), Room::default());
        self.to = String::new();
    }
    fn news(&mut self, j: Json) {
        let room = text_of(&j, "room");
        match text_of(&j, "is").as_str() {
            "on" => {
                self.nick = text_of(&j, "nick");
                self.said = format!("Connected as {}.  /join #room, /nick name, /me does something", self.nick);
            }
            "joined" => {
                self.rooms.entry(room.clone()).or_default();
                self.to = room;
            }
            "left" => {
                self.rooms.remove(&room);
                if self.to == room {
                    self.to = self.rooms.keys().next_back().cloned().unwrap_or_default();
                }
            }
            "names" => {
                if let Some(r) = self.rooms.get_mut(&room) {
                    r.names = j.get("list").texts();
                }
            }
            "topic" => self.rooms.entry(room).or_default().topic = text_of(&j, "text"),
            "msg" => {
                let line = Line { time: text_of(&j, "time"), who: text_of(&j, "who"), text: text_of(&j, "text"), mine: yes(&j, "mine"), act: yes(&j, "act"), me: yes(&j, "me") };
                let private = !room.starts_with(['#', '&']) && !room.is_empty();
                if !line.mine && !line.who.is_empty() && (line.me || private) {
                    self.asks.push(Ask::Tell(line.who.clone(), line.text.clone()));
                }
                let r = self.rooms.entry(room.clone()).or_default();
                r.add(line);
                r.unread = room != self.to;
            }
            "error" => self.said = text_of(&j, "text"),
            _ => {}
        }
    }
    fn parts(r: Rect) -> (Rect, Rect, Rect, Rect) {
        let names = if r.w > 620 { 130 } else { 0 };
        (Rect::new(10, 10, 140, r.h - 44), Rect::new(158, 34, r.w - 168 - names, r.h - 34 - 74), Rect::new(r.w - names, 34, names - 10, r.h - 34 - 34), Rect::new(158, r.h - 66, r.w - 168 - names - 78, 32))
    }
    fn names(&self) -> Vec<String> {
        self.rooms.keys().cloned().collect()
    }
    fn go(&mut self, id: String) {
        if let Some(r) = self.rooms.get_mut(&id) {
            r.unread = false;
            self.to = id;
        }
    }
    fn send(&mut self) {
        let t = self.field.get();
        if !t.trim().is_empty() {
            let to = self.to.clone();
            if let Some(b) = &mut self.back {
                b.say("text", &format!(r#", "to": {}, "text": {}"#, quote(&to), quote(&t)));
            }
            self.field = Field::default();
            self.rooms.entry(to).or_default().up = 0;
        }
    }
    fn field_rect(i: usize, r: Rect) -> Rect {
        Rect::new(r.w / 2 - 100, 150 + i as i32 * 44, 260, 32)
    }
    fn net_rect(i: usize, r: Rect) -> Rect {
        Rect::new(r.w / 2 - 216 + i as i32 * 110, 90, 102, 34)
    }
}

impl Native for Rooms {
    fn title(&self) -> String {
        if self.to.is_empty() { "Chat".into() } else { format!("Chat: {}", self.to) }
    }
    fn size(&self) -> (i32, i32) {
        (780, 480)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        if self.back.is_none() {
            c.text_big(r.x + (r.w - 2 * text_width("Chat")) / 2, r.y + 30, "Chat", l.text, 2);
            for (i, n) in NETS.iter().enumerate() {
                button(c, Rooms::net_rect(i, r).shift(r.x, r.y), n.1, l, i == self.net);
            }
            for (i, t) in ["Server", "Room", "Your name"].iter().enumerate() {
                let q = Rooms::field_rect(i, r).shift(r.x, r.y);
                c.text(q.x - 14 - text_width(t), q.y + 8, t, l.text);
                self.form[i].draw(c, q, l, i == self.at);
            }
            let q = Rooms::field_rect(3, r).shift(r.x, r.y);
            button(c, Rect::new(q.x, q.y + 4, 130, 32), "Join", l, true);
            c.text_center(Rect::new(r.x, r.bottom() - 40, r.w, 20), &self.said, l.dim);
            return;
        }
        let (a, b, n, f) = Rooms::parts(r);
        let v: Vec<_> = self.rooms.iter().map(|(k, m)| (if k.is_empty() { "Server".into() } else { k.clone() }, String::new(), m.unread, *k == self.to)).collect();
        side(c, a.shift(r.x, r.y), &v, l);
        if let Some(room) = self.rooms.get_mut(&self.to) {
            c.text_fit(r.x + b.x + 2, r.y + 12, r.w - b.x - 14, &room.topic, l.dim);
            room.draw(c, b.shift(r.x, r.y), l);
            if n.w > 0 {
                let q = n.shift(r.x, r.y);
                well(c, q, l);
                let old = c.push_clip(q.inset(4));
                for (i, t) in room.names.iter().enumerate().take((q.h / 18) as usize) {
                    c.text_fit(q.x + 10, q.y + 6 + i as i32 * 18, q.w - 18, t, name_colour(t, l));
                }
                c.set_clip(old);
            }
        }
        self.field.draw(c, f.shift(r.x, r.y), l, true);
        button(c, Rect::new(r.x + f.right() + 8, r.y + f.y, 70, 32), "Send", l, true);
        c.text_fit(r.x + 12, r.bottom() - 25, r.w - 24, &self.said, l.dim);
    }
    fn key(&mut self, k: &Key) -> bool {
        if self.back.is_none() {
            match k.sym {
                Sym::Tab | Sym::Down => self.at = (self.at + 1) % 3,
                Sym::Up => self.at = (self.at + 2) % 3,
                Sym::Enter => self.begin(),
                _ => return self.form[self.at].key(k),
            }
            return true;
        }
        match k.sym {
            Sym::Enter => self.send(),
            Sym::Up | Sym::Down => {
                let v = self.names();
                let i = v.iter().position(|n| *n == self.to).unwrap_or(0);
                self.go(v[(i + if k.sym == Sym::Up { v.len() - 1 } else { 1 }) % v.len()].clone());
            }
            Sym::PageUp | Sym::PageDown => {
                if let Some(r) = self.rooms.get_mut(&self.to) {
                    r.up += if k.sym == Sym::PageUp { 120 } else { -120 };
                }
            }
            Sym::Tab => {
                // the rest of a name
                let t = self.field.get();
                let start = t.rfind(' ').map_or(0, |i| i + 1);
                let part = t[start..].to_lowercase();
                let full = self.rooms.get(&self.to).and_then(|r| r.names.iter().find(|n| !part.is_empty() && n.to_lowercase().starts_with(&part)).cloned());
                if let Some(n) = full {
                    self.field = Field::new(&format!("{}{}{}", &t[..start], n, if start == 0 { ": " } else { " " }));
                    self.field.all = false;
                }
            }
            _ => return self.field.key(k),
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Mouse::Wheel(n) = m {
            if let Some(r) = self.rooms.get_mut(&self.to) {
                r.up -= n * 17;
            }
            return true;
        }
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        if self.back.is_none() {
            if let Some(i) = (0..4).find(|i| Rooms::net_rect(*i, r).contains(x, y)) {
                self.choose_net(i);
            } else if let Some(i) = (0..3).find(|i| Rooms::field_rect(*i, r).contains(x, y)) {
                self.at = i;
                self.form[i].click(x - Rooms::field_rect(i, r).x, 260);
            } else if Rooms::field_rect(3, r).contains(x, y - 4) {
                self.begin();
            }
            return true;
        }
        let (a, _, n, f) = Rooms::parts(r);
        if let Some(id) = side_at(a, x, y).and_then(|i| self.names().get(i).cloned()) {
            self.go(id);
        } else if n.contains(x, y) {
            // a private talk with that one
            let who = self.rooms.get(&self.to).and_then(|r| r.names.get(((y - n.y - 6) / 18) as usize).cloned());
            if let Some(w) = who.filter(|w| m == Mouse::Double && *w != self.nick) {
                self.rooms.entry(w.clone()).or_default();
                self.to = w;
            }
        } else if f.contains(x, y) {
            self.field.click(x - f.x, f.w);
        } else if y >= f.y && y < f.bottom() && x > f.right() && x < f.right() + 78 {
            self.send();
        }
        true
    }
    fn tick(&mut self) -> bool {
        let mut again = false;
        while let Some(j) = self.back.as_mut().and_then(Back::news) {
            self.news(j);
            again = true;
        }
        again
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn paste(&mut self, t: &str) -> bool {
        if self.back.is_none() { &mut self.form[self.at] } else { &mut self.field }.insert(&t.replace('\n', " "));
        true
    }
    fn dump(&self) -> String {
        format!("{} {:?} {}\n{}", self.to, self.names(), self.said, self.rooms.get(&self.to).map_or(String::new(), |r| format!("{:?}\n", r.names) + &r.lines.iter().map(|l| format!("{}: {}\n", l.who, l.text)).collect::<String>()))
    }
}

// --- email ------------------------------------------------------------------------------------------
/// Alpine's settings have an account this can use (not one that signs in
/// with a web browser).
pub fn has_account() -> bool {
    std::fs::read_to_string(home().join(".pinerc")).is_ok_and(|t| t.lines().any(|l| l.starts_with("inbox-path={") && !l.contains("auth=xoauth2")))
}

struct Letter {
    uid: i64,
    from: String,
    subject: String,
    date: String,
    seen: bool,
    answered: bool,
}
struct Reading {
    uid: i64,
    from: String,
    to: String,
    subject: String,
    date: String,
    reply: String,
    files: Vec<String>,
    /// The words alone: for replies, copying, and letters without HTML.
    area: Area,
    /// The letter as it was written, when it was written in HTML.
    rich: Option<crate::web::Rich>,
}
struct Writing {
    fields: [Field; 2],
    area: Area,
    at: usize,
    re: i64,
    files: Vec<String>,
    sending: bool,
}
pub struct Mail {
    back: Option<Back>,
    user: String,
    folders: Vec<(String, String)>,
    folder: String,
    list: Vec<Letter>,
    total: i64,
    sel: usize,
    top: usize,
    rows: usize,
    open: Option<Reading>,
    write: Option<Writing>,
    ask: Option<Asking>,
    password: String,
    busy: bool,
    said: String,
    drag: bool,
    asks: Vec<Ask>,
}
const MAIL_TOOLS: [&str; 9] = ["Write", "Reply", "Forward", "Delete", "", "Unread", "Refresh", "", "Account…"];
const WRITE_TOOLS: [&str; 4] = ["Send", "Add a file…", "", "Throw away"];
const FOLDERS: i32 = 150;

impl Mail {
    pub fn new() -> Mail {
        Mail {
            back: Back::start(&["mail"]),
            user: String::new(),
            folders: vec![],
            folder: String::new(),
            list: vec![],
            total: 0,
            sel: 0,
            top: 0,
            rows: 1,
            open: None,
            write: None,
            ask: None,
            password: String::new(),
            busy: true,
            said: "Opening your mailbox…".into(),
            drag: false,
            asks: vec![],
        }
    }
    fn say(&mut self, what: &str, more: &str) {
        self.busy = true;
        if let Some(b) = &mut self.back {
            b.say(what, more);
        }
    }
    fn news(&mut self, j: Json) {
        match text_of(&j, "is").as_str() {
            "account" => self.user = text_of(&j, "user"),
            "password" => {
                self.busy = false;
                let t = text_of(&j, "text");
                let t = format!("{}The password for {}\\n(many providers want an app password here):", if t.is_empty() { String::new() } else { format!("{}\\n\\n", t) }, self.user);
                self.ask = asking("password", &["--title", "Email", "--ok-label", "Next", "--insecure", "--passwordbox", &t, "0", "0"]);
            }
            "in" => self.said = "Connected".into(),
            "folders" => self.folders = list(&j, "list").iter().map(|f| (text_of(f, "id"), text_of(f, "name"))).collect(),
            "list" => {
                let old = self.list.get(self.sel).map(|l| l.uid);
                if text_of(&j, "folder") != self.folder {
                    (self.folder, self.sel, self.top, self.open) = (text_of(&j, "folder"), 0, 0, None);
                }
                self.total = j.get("total").int();
                self.list = list(&j, "list").iter().map(|m| Letter { uid: m.get("uid").int(), from: text_of(m, "from"), subject: text_of(m, "subject"), date: text_of(m, "date"), seen: yes(m, "seen"), answered: yes(m, "answered") }).collect();
                self.sel = self.list.iter().position(|l| Some(l.uid) == old).unwrap_or(self.sel).min(self.list.len().saturating_sub(1));
                let new = self.list.iter().filter(|l| !l.seen).count();
                self.said = format!("{} messages, {} unread", self.total, new);
            }
            "message" => {
                let mut area = Area::new(&text_of(&j, "text"));
                area.read_only = true;
                let uid = j.get("uid").int();
                self.said.clear();
                if let Some(l) = self.list.iter_mut().find(|l| l.uid == uid) {
                    l.seen = true;
                }
                let html = text_of(&j, "html");
                let rich = (!html.trim().is_empty()).then(|| crate::web::Rich::new(&html)).filter(|r| !r.empty());
                self.open = Some(Reading { uid, from: text_of(&j, "from"), to: text_of(&j, "to"), subject: text_of(&j, "subject"), date: text_of(&j, "date"), reply: text_of(&j, "reply"), files: j.get("files").texts(), area, rich });
            }
            "sent" => {
                self.write = None;
                self.said = "Your message is on its way.".into();
                self.asks.push(Ask::Note("Email".into(), "Your message was sent.".into()));
            }
            "ready" => self.busy = false,
            "error" => {
                self.busy = false;
                self.said = text_of(&j, "text");
                if let Some(w) = &mut self.write {
                    w.sending = false;
                }
            }
            _ => self.said = text_of(&j, "text"),
        }
    }
    fn begin(&mut self, to: &str, subject: &str, text: &str, re: i64) {
        let mut area = Area::new(text);
        area.changed = false;
        let mut fields = [Field::new(to), Field::new(subject)];
        fields.iter_mut().for_each(|f| f.all = false);
        self.write = Some(Writing { at: if to.is_empty() { 0 } else { 2 }, fields, area, re, files: vec![], sending: false });
    }
    fn tool(&mut self, i: usize) {
        let uid = self.list.get(self.sel).map(|l| l.uid);
        match (MAIL_TOOLS[i], &self.open) {
            ("Write", _) => self.begin("", "", "", 0),
            ("Reply", Some(m)) => {
                let quoted: String = m.area.text().lines().map(|l| format!("> {}\n", l)).collect();
                let s = if m.subject.to_lowercase().starts_with("re:") { m.subject.clone() } else { format!("Re: {}", m.subject) };
                let (to, t, uid) = (m.reply.clone(), format!("\n\n{} wrote on {}:\n{}", m.from, m.date, quoted), m.uid);
                self.begin(&to, &s, &t, uid);
            }
            ("Forward", Some(m)) => {
                let t = format!("\n\n--- Forwarded message ---\nFrom: {}\nDate: {}\nSubject: {}\n\n{}", m.from, m.date, m.subject, m.area.text());
                let s = format!("Fwd: {}", m.subject);
                self.begin("", &s, &t, 0);
            }
            ("Delete", _) => {
                if let Some(u) = uid {
                    self.open = None;
                    self.say("delete", &format!(r#", "uid": {}"#, u));
                }
            }
            ("Unread", _) => {
                if let Some(u) = uid {
                    self.open = None;
                    self.say("unseen", &format!(r#", "uid": {}"#, u));
                }
            }
            ("Refresh", _) => self.say("refresh", ""),
            ("Account…", _) => self.asks.push(Ask::Run("Mail".into(), "Email account".into(), vec!["/usr/lib/kilobyte/apps/mail".into(), "--setup".into()])),
            _ => self.said = "Open a message first.".into(),
        }
    }
    fn write_tool(&mut self, i: usize) {
        let Some(w) = &mut self.write else { return };
        match WRITE_TOOLS[i] {
            "Send" if w.sending => {}
            "Send" => {
                let to = w.fields[0].get();
                if !to.contains('@') {
                    self.said = "Who is it for? The address is missing.".into();
                    w.at = 0;
                    return;
                }
                w.sending = true;
                let files = w.files.iter().map(|f| quote(f)).collect::<Vec<_>>().join(", ");
                let more = format!(r#", "to": {}, "subject": {}, "text": {}, "re": {}, "files": [{}]"#, quote(&to), quote(&w.fields[1].get()), quote(&w.area.text()), w.re, files);
                self.said = "Sending…".into();
                self.say("send", &more);
            }
            "Add a file…" => self.ask = asking("file", &["--title", "Add a file", "--ok-label", "Add", "--fselect", &format!("{}/", home().display()), "0", "0"]),
            _ => {
                if w.area.changed {
                    self.ask = asking("throw", &["--title", "Throw away", "--defaultno", "--yesno", "Throw this message away?", "0", "0"]);
                } else {
                    self.write = None;
                }
            }
        }
    }
    fn answers(&mut self) {
        let Some((what, code, text)) = answered(&mut self.ask) else { return };
        match (what, code) {
            ("password", 0) => {
                self.password = text;
                self.ask = asking("keep", &["--title", "Email", "--defaultno", "--yes-label", "Remember it", "--no-label", "Only for now", "--yesno", "Remember the password on this computer?\\n\\nIt is kept in a file in your home folder that only you (and the administrator) can read. It is not encrypted.", "0", "0"]);
            }
            ("password", _) => self.asks.push(Ask::Close),
            ("keep", _) => {
                let p = std::mem::take(&mut self.password);
                self.said = "Signing in…".into();
                self.say("login", &format!(r#", "password": {}, "remember": {}"#, quote(&p), code == 0));
            }
            ("file", 0) => {
                if let Some(w) = &mut self.write {
                    w.files.push(text);
                }
            }
            ("throw", 0) => self.write = None,
            ("leave", 0) => {
                self.write = None;
                self.asks.push(Ask::Close);
            }
            _ => {}
        }
    }
    fn read(&mut self) {
        if let Some(u) = self.list.get(self.sel).map(|l| l.uid) {
            self.said = "Fetching the message…".into();
            self.say("read", &format!(r#", "uid": {}"#, u));
        }
    }
    fn step(&mut self, n: i32) {
        self.sel = (self.sel as i32 + n).clamp(0, (self.list.len() as i32 - 1).max(0)) as usize;
        self.top = self.top.min(self.sel).max((self.sel + 1).saturating_sub(self.rows));
    }
    fn parts(r: Rect) -> (Rect, Rect, Rect) {
        let h = (r.h - 42 - 30) * 2 / 5;
        (Rect::new(10, 42, FOLDERS, r.h - 42 - 30), Rect::new(FOLDERS + 18, 42, r.w - FOLDERS - 28, h), Rect::new(FOLDERS + 18, 42 + h + 8, r.w - FOLDERS - 28, r.h - 42 - 30 - h - 8))
    }
    /// Where an HTML letter is shown, in the part `d` below the list.
    fn letter_rect(d: Rect) -> Rect {
        Rect::new(d.x + 2, d.y + 48, d.w - 4, d.h - 50)
    }
    /// A link in a letter was clicked.
    fn follow(&mut self, url: &str) {
        if let Some(to) = url.strip_prefix("mailto:") {
            let (to, rest) = to.split_once('?').unwrap_or((to, ""));
            let subject = rest.split('&').find_map(|p| p.strip_prefix("subject=")).unwrap_or("").replace("%20", " ").replace('+', " ");
            self.begin(&to.replace("%40", "@"), &subject, "", 0);
        } else if url.starts_with("https://") || url.starts_with("http://") {
            self.asks.push(Ask::With("mb:browser", PathBuf::from(url)));
        } else {
            self.said = "This link cannot be opened from here.".into();
        }
    }
    fn area_rect(r: Rect) -> Rect {
        Rect::new(12, 122, r.w - 24, r.h - 122 - 32)
    }
}

impl Native for Mail {
    fn title(&self) -> String {
        if let Some(w) = &self.write { return format!("Write: {}", w.fields[1].get()); }
        self.open.as_ref().map_or("Email".into(), |m| m.subject.clone())
    }
    fn size(&self) -> (i32, i32) {
        (860, 540)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let over = self.open.as_ref().and_then(|m| m.rich.as_ref()).map(|x| x.over.clone()).filter(|o| !o.is_empty() && self.write.is_none());
        match &over {
            Some(o) => c.text_fit(r.x + 12, r.bottom() - 23, r.w - 24, &format!("Opens {}", o), l.accent),
            None => c.text_fit(r.x + 12, r.bottom() - 23, r.w - 24, &self.said, if self.busy { l.accent } else { l.dim }),
        };
        if let Some(w) = &mut self.write {
            draw_tools(c, r, &WRITE_TOOLS, 8, l, |i| i == 0);
            for (i, t) in ["To", "Subject"].iter().enumerate() {
                let y = r.y + 44 + i as i32 * 36;
                c.text(r.x + 14, y + 7, t, l.dim);
                w.fields[i].draw(c, Rect::new(r.x + 76, y, r.w - 88, 30), l, w.at == i && self.ask.is_none());
            }
            let a = Mail::area_rect(r).shift(r.x, r.y);
            well(c, a, l);
            w.area.draw(c, a.inset(6), l, w.at == 2 && self.ask.is_none());
            if !w.files.is_empty() {
                let t = w.files.iter().map(|f| f.rsplit('/').next().unwrap_or(f)).collect::<Vec<_>>().join(", ");
                let t = format!("With: {}", t);
                c.text(r.right() - 14 - text_width(&t), r.y + 14, &t, l.text);
            }
        } else {
            draw_tools(c, r, &MAIL_TOOLS, 8, l, |_| false);
            let (a, b, d) = Mail::parts(r);
            let a = a.shift(r.x, r.y);
            well(c, a, l);
            for (i, (id, name)) in self.folders.iter().enumerate().take(((a.h - 8) / 24) as usize) {
                let q = Rect::new(a.x + 4, a.y + 4 + i as i32 * 24, a.w - 8, 24);
                let on = *id == self.folder;
                if on {
                    c.chip(q, l.accent);
                }
                let name = if id.eq_ignore_ascii_case("INBOX") { "Inbox" } else { name };
                crate::words::raw(|| c.text_fit(q.x + 8, q.y + 4, q.w - 14, name.rsplit(['/', '.']).next().unwrap_or(name), if on { l.on_accent } else { l.text }));
            }
            let b = b.shift(r.x, r.y);
            well(c, b, l);
            let i = b.inset(4);
            self.rows = (i.h / 24).max(1) as usize;
            let old = c.push_clip(i);
            for (n, m) in self.list.iter().enumerate().skip(self.top).take(self.rows + 1) {
                let q = Rect::new(i.x, i.y + (n - self.top) as i32 * 24, i.w - 9, 24);
                let on = n == self.sel;
                if on {
                    c.chip(q, l.accent);
                }
                let ink = if on { l.on_accent } else if m.seen { l.dim } else { l.text };
                if !m.seen {
                    c.fill(Rect::new(q.x + 6, q.y + 9, 6, 6), if on { ink } else { l.accent });
                } else if m.answered {
                    c.text(q.x + 4, q.y + 4, "←", ink);
                }
                let w = (q.w / 3).min(220);
                crate::words::raw(|| c.text_fit(q.x + 20, q.y + 4, w - 28, &m.from, ink));
                let dw = text_width(&m.date);
                crate::words::raw(|| c.text_fit(q.x + w, q.y + 4, q.w - w - dw - 20, &m.subject, ink));
                c.text(q.right() - dw - 6, q.y + 4, &m.date, ink);
            }
            if self.list.is_empty() {
                c.text_center(i, if self.busy { "One moment…" } else { "Nothing in here" }, l.dim);
            }
            c.set_clip(old);
            scroll_mark(c, Rect::new(i.right() - 7, i.y, 7, i.h), self.top as i32, self.rows as i32, self.list.len() as i32, l);
            let d = d.shift(r.x, r.y);
            well(c, d, l);
            if let Some(m) = &mut self.open {
                crate::words::raw(|| c.text_fit(d.x + 12, d.y + 8, d.w - 24, &m.subject, l.text));
                let mut line = format!("{}   to {}   {}", m.from, m.to, m.date);
                line.truncate(line.char_indices().nth(300).map_or(line.len(), |x| x.0));
                crate::words::raw(|| c.text_fit(d.x + 12, d.y + 26, d.w - 24 - if m.files.is_empty() { 0 } else { 130 }, &line, l.dim));
                if !m.files.is_empty() {
                    button(c, Rect::new(d.right() - 128, d.y + 7, 120, 28), &format!("Save {} file{}", m.files.len(), if m.files.len() == 1 { "" } else { "s" }), l, false);
                }
                c.fill(Rect::new(d.x + 10, d.y + 46, d.w - 20, 1), mix(l.well, l.dim, 80));
                match &mut m.rich {
                    Some(x) => x.draw(c, Mail::letter_rect(d), l),
                    None => m.area.draw(c, Rect::new(d.x + 8, d.y + 52, d.w - 12, d.h - 58), l, false),
                }
            }
        }
        if let Some(a) = &mut self.ask {
            a.form.draw(c, r, l);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.key(k);
            self.answers();
            return used;
        }
        if let Some(w) = &mut self.write {
            match k.sym {
                Sym::Enter if k.mods & CTRL != 0 => self.write_tool(0),
                Sym::Tab => w.at = (w.at + if k.mods & SHIFT != 0 { 2 } else { 1 }) % 3,
                Sym::Enter if w.at < 2 => w.at += 1,
                _ if w.at < 2 => return w.fields[w.at].key(k),
                _ => return w.area.key(k),
            }
            return true;
        }
        match k.sym {
            Sym::Up => self.step(-1),
            Sym::Down => self.step(1),
            Sym::PageUp | Sym::PageDown if self.open.is_some() => {
                if let Some(m) = &mut self.open {
                    match &mut m.rich {
                        Some(x) => x.scroll(if k.sym == Sym::PageUp { -300 } else { 300 }),
                        None => m.area.scroll(if k.sym == Sym::PageUp { -10 } else { 10 }),
                    }
                }
            }
            Sym::PageUp => self.step(-10),
            Sym::PageDown => self.step(10),
            Sym::Enter => self.read(),
            Sym::Delete => self.tool(3),
            Sym::Char('n' | 'w') => self.tool(0),
            Sym::Char('r') => self.tool(1),
            Sym::Char('f') => self.tool(2),
            Sym::F(5) => self.tool(6),
            Sym::Esc => self.open = None,
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.answers();
            return used;
        }
        let down = matches!(m, Mouse::Down(1) | Mouse::Double);
        if let Some(w) = &mut self.write {
            let a = Mail::area_rect(r).inset(6);
            match m {
                Mouse::Wheel(n) => w.area.scroll(n),
                Mouse::Double if a.contains(x, y) => w.area.word(),
                Mouse::Move if self.drag => w.area.click(x - a.x - 4, y - a.y, true),
                Mouse::Up(_) => self.drag = false,
                _ if down => {
                    if let Some(i) = tool_at(&WRITE_TOOLS, 8, x, y) {
                        self.write_tool(i);
                    } else if y < 116 && y > 42 {
                        w.at = ((y - 44) / 36).clamp(0, 1) as usize;
                        w.fields[w.at].click(x - 76, r.w - 88);
                    } else if a.contains(x, y) {
                        w.at = 2;
                        w.area.click(x - a.x - 4, y - a.y, false);
                        self.drag = true;
                    }
                }
                _ => return false,
            }
            return true;
        }
        let (a, b, d) = Mail::parts(r);
        match m {
            Mouse::Wheel(n) if d.contains(x, y) => {
                if let Some(o) = &mut self.open {
                    match &mut o.rich {
                        Some(rich) => rich.scroll(n * 24),
                        None => o.area.scroll(n),
                    }
                }
            }
            Mouse::Move => {
                let v = Mail::letter_rect(d);
                let inside = v.contains(x, y);
                return match self.open.as_mut().and_then(|o| o.rich.as_mut()) {
                    Some(rich) => rich.hover(if inside { x - v.x } else { -1 }, if inside { y - v.y } else { -1 }),
                    None => false,
                };
            }
            Mouse::Wheel(n) if b.contains(x, y) => {
                self.top = (self.top as i32 + n).clamp(0, self.list.len().saturating_sub(self.rows) as i32) as usize;
                // at the end: older ones, too
                if self.top + self.rows >= self.list.len() && n > 0 && (self.list.len() as i64) < self.total && !self.busy {
                    self.say("more", "");
                }
            }
            _ if down => {
                if let Some(i) = tool_at(&MAIL_TOOLS, 8, x, y) {
                    self.tool(i);
                } else if a.contains(x, y) {
                    if let Some((id, _)) = self.folders.get(((y - a.y - 4) / 24) as usize).cloned() {
                        self.open = None;
                        self.said = "Opening the folder…".into();
                        self.say("folder", &format!(r#", "id": {}"#, quote(&id)));
                    }
                } else if b.contains(x, y) {
                    let i = self.top + ((y - b.y - 4).max(0) / 24) as usize;
                    if i < self.list.len() {
                        self.sel = i;
                        self.read();
                    }
                } else if let Some(u) = self.open.as_ref().and_then(|o| o.rich.as_ref()).filter(|_| Mail::letter_rect(d).contains(x, y)).and_then(|r| r.link_at(x - Mail::letter_rect(d).x, y - Mail::letter_rect(d).y)) {
                    self.follow(&u);
                } else if let Some(o) = self.open.as_ref().filter(|o| !o.files.is_empty() && Rect::new(d.right() - 128, d.y + 7, 120, 28).contains(x, y)) {
                    let more = format!(r#", "uid": {}"#, o.uid);
                    self.say("files", &more);
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        true
    }
    fn tick(&mut self) -> bool {
        let mut again = false;
        while let Some(j) = self.back.as_mut().and_then(Back::news) {
            self.news(j);
            again = true;
        }
        again
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn closing(&mut self) -> bool {
        if self.write.as_ref().is_some_and(|w| w.area.changed) {
            if self.ask.is_none() {
                self.ask = asking("leave", &["--title", "Not sent yet", "--defaultno", "--yes-label", "Throw it away", "--no-label", "Go on writing", "--yesno", "The message you are writing was not sent.", "0", "0"]);
            }
            return false;
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        if let Some(a) = &mut self.ask {
            return a.form.paste(t);
        }
        match &mut self.write {
            Some(w) if w.at < 2 => w.fields[w.at].insert(t),
            Some(w) => w.area.insert(t),
            None => return false,
        }
        true
    }
    fn copy(&self) -> Option<String> {
        match (&self.write, &self.open) {
            (Some(w), _) => w.area.copy(),
            (_, Some(m)) => Some(m.area.text()),
            _ => None,
        }
    }
    fn dump(&self) -> String {
        if let Some(a) = &self.ask {
            return a.form.dump();
        }
        let l: String = self.list.iter().map(|m| format!("{} | {} | {}{}\n", m.from, m.subject, m.date, if m.seen { "" } else { " *" })).collect();
        format!("{:?}\n{}{}\n{}", self.folders.iter().map(|f| &f.1).collect::<Vec<_>>(), l, self.open.as_ref().map_or(String::new(), |o| o.area.text()), self.said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_in_a_letter() {
        let mut m = Mail::new();
        m.follow("https://shop.example/track?id=1");
        assert!(matches!(m.asks().as_slice(), [Ask::With("mb:browser", p)] if p.to_string_lossy() == "https://shop.example/track?id=1"));
        m.follow("javascript:alert(1)");
        assert!(m.asks().is_empty() && m.write.is_none());
        m.follow("mailto:ann%40example.org?subject=Hello%20there");
        let w = m.write.as_ref().expect("a new letter");
        assert_eq!((w.fields[0].get(), w.fields[1].get()), ("ann@example.org".to_string(), "Hello there".to_string()));
    }
}
