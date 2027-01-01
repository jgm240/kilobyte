// (Part of desk.rs.) Quick settings: what one changes often, in one place
// behind the signs for network, sound and battery in the dock. Wi-Fi and
// Bluetooth have a page each (rootfs/usr/lib/kilobyte/quick does the work).

const QUICK: &str = "/usr/lib/kilobyte/quick";
const QUICK_W: i32 = 400;
const QROW: i32 = 32;
/// The switches on the first page.
const TOGGLES: [&str; 6] = ["Do not disturb", "Dark", "Night light", "Show on TV", "Screenshot", "Full resolution"];

#[derive(Clone, Debug, Default, PartialEq)]
struct Net {
    dbm: i32,
    secured: bool,
    known: bool,
    now: bool,
    ssid: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct WifiNow {
    /// ON, OFF or NONE (no adapter)
    state: String,
    now: String,
    nets: Vec<Net>,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct BtDev {
    now: bool,
    audio: bool,
    mac: String,
    name: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct BtNow {
    state: String,
    devs: Vec<BtDev>,
}
enum QuickNews {
    Wifi(WifiNow),
    Bt(BtNow),
    Output(String),
    /// How something that was asked for went.
    Done(String),
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum QPage {
    #[default]
    Main,
    Wifi,
    Bt,
}
#[derive(Default)]
struct Quick {
    page: QPage,
    wifi: Option<WifiNow>,
    bt: Option<BtNow>,
    output: String,
    asked: Option<Instant>,
    scanned: Option<Instant>,
    /// What is being done just now, and how the last thing went.
    busy: String,
    said: String,
    /// A network that wants a password, and the password so far.
    pass: Option<(String, Field)>,
}

fn parse_wifi(t: &str) -> WifiNow {
    let mut w = WifiNow::default();
    for l in t.lines() {
        let f: Vec<&str> = l.splitn(7, '\t').collect();
        match f.as_slice() {
            ["state", s, now] => (w.state, w.now) = (s.to_string(), now.to_string()),
            ["state", s] => w.state = s.to_string(),
            ["net", dbm, sec, known, now, ssid] => w.nets.push(Net { dbm: dbm.parse().unwrap_or(-90), secured: *sec == "1", known: *known == "1", now: *now == "1", ssid: ssid.to_string() }),
            _ => {}
        }
    }
    w
}
fn parse_bt(t: &str) -> BtNow {
    let mut b = BtNow::default();
    for l in t.lines() {
        let f: Vec<&str> = l.splitn(5, '\t').collect();
        match f.as_slice() {
            ["state", s] => b.state = s.to_string(),
            ["dev", now, audio, mac, name] => b.devs.push(BtDev { now: *now == "1", audio: *audio == "1", mac: mac.to_string(), name: name.to_string() }),
            _ => {}
        }
    }
    // (the connected ones first)
    b.devs.sort_by_key(|d| !d.now);
    b
}
/// Run the helper; what it said.
fn run_quick(args: &[String], input: Option<&str>) -> String {
    let mut c = Command::new(QUICK);
    c.args(args).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut p) = c.spawn() else { return String::new() };
    if let (Some(t), Some(mut s)) = (input, p.stdin.take()) {
        let _ = writeln!(s, "{}", t);
    }
    p.wait_with_output().map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned())
}
/// Four bars, by the strength of a network.
fn bars(dbm: i32) -> i32 {
    match dbm {
        d if d >= -55 => 4,
        d if d >= -67 => 3,
        d if d >= -75 => 2,
        _ => 1,
    }
}

impl Desk {
    // --- what it knows ---------------------------------------------------------------------------
    /// Ask again what Wi-Fi, Bluetooth and the sound do.
    fn quick_refresh(&mut self) {
        self.quick.asked = Some(Instant::now());
        if !self.kilobyte {
            return;
        }
        for what in ["wifi", "bt", "output"] {
            let tx = self.jobs.0.clone();
            std::thread::spawn(move || {
                let t = run_quick(&[what.to_string()], None);
                let _ = tx.send(Job::Quick(match what {
                    "wifi" => QuickNews::Wifi(parse_wifi(&t)),
                    "bt" => QuickNews::Bt(parse_bt(&t)),
                    _ => QuickNews::Output(t.trim().to_string()),
                }));
            });
        }
    }
    /// Do something; it says how it went, and then everything is asked again.
    fn quick_do(&mut self, args: &[&str], input: Option<String>, busy: String) {
        self.quick.busy = busy;
        self.quick.said.clear();
        self.hurt_pop();
        if !self.kilobyte {
            return;
        }
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || {
            let t = run_quick(&args, input.as_deref());
            let _ = tx.send(Job::Quick(QuickNews::Done(t.trim().to_string())));
            for what in ["wifi", "bt", "output"] {
                let t = run_quick(&[what.to_string()], None);
                let _ = tx.send(Job::Quick(match what {
                    "wifi" => QuickNews::Wifi(parse_wifi(&t)),
                    "bt" => QuickNews::Bt(parse_bt(&t)),
                    _ => QuickNews::Output(t.trim().to_string()),
                }));
            }
        });
    }
    fn quick_news(&mut self, n: QuickNews) {
        match n {
            QuickNews::Wifi(w) => self.quick.wifi = Some(w),
            QuickNews::Bt(b) => self.quick.bt = Some(b),
            QuickNews::Output(o) => self.quick.output = o,
            QuickNews::Done(t) => {
                let busy = std::mem::take(&mut self.quick.busy);
                let (ok, why) = t.split_once('\t').unwrap_or((&t, ""));
                self.quick.said = match (ok, why) {
                    ("fail", "password") => {
                        // (a network that wants one: ask for it here)
                        if let Some(ssid) = busy.strip_prefix("Joining ") {
                            let mut f = Field::new("");
                            f.hidden = true;
                            self.quick.pass = Some((ssid.to_string(), f));
                        }
                        "It needs a password.".into()
                    }
                    ("fail", why) => why.to_string(),
                    ("ok", "nosound") => "Connected, but it takes no sound.".into(),
                    ("ok", "sound") => "Connected: the sound goes there now.".into(),
                    ("ok", _) => String::new(),
                    _ => String::new(),
                };
            }
        }
        if matches!(self.pop, Some(Pop::Quick)) {
            self.hurt_pop();
        }
    }
    /// While it is open: what is around changes (every few seconds).
    fn quick_tick(&mut self) {
        if !matches!(self.pop, Some(Pop::Quick)) || !self.quick.busy.is_empty() {
            return;
        }
        if self.quick.page == QPage::Wifi && self.quick.scanned.is_none_or(|t| t.elapsed() > Duration::from_secs(12)) {
            self.quick.scanned = Some(Instant::now());
            if self.kilobyte {
                std::thread::spawn(|| run_quick(&["wifi-scan".to_string()], None));
            }
        }
        if self.quick.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.quick_refresh();
        }
    }
    fn open_quick(&mut self) {
        self.quick.page = QPage::Main;
        (self.quick.pass, self.quick.said) = (None, String::new());
        self.show_pop(Pop::Quick);
        self.quick_refresh();
    }

    // --- where things are --------------------------------------------------------------------------
    /// What plays just now (or was played last), and in which window.
    fn now_playing(&self) -> Option<(u32, String, bool)> {
        let mut v: Vec<(u32, String, bool)> = self.windows.iter().rev().filter_map(|w| match &w.body {
            Body::Native(n) => n.plays().map(|on| (w.id, w.title.clone(), on)),
            _ => None,
        }).collect();
        v.sort_by_key(|x| !x.2);
        v.into_iter().next()
    }
    fn quick_height(&self) -> i32 {
        match self.quick.page {
            QPage::Main => {
                let mut h = 12 + 58 + 8 + 2 * 36 + 8;
                h += if tune::light().is_some() { 50 } else { 0 } + 50;
                h += if self.now_playing().is_some() { 46 } else { 0 };
                h + 26 + 52
            }
            _ => 452,
        }
        .min(self.work().h - 12)
    }
    fn quick_rect(&self) -> Rect {
        self.beside(self.rail_place(&Hit::Status), QUICK_W, self.quick_height())
    }
    fn quick_tiles(r: Rect) -> [Rect; 2] {
        let w = (r.w - 24 - 8) / 2;
        [Rect::new(r.x + 12, r.y + 12, w, 58), Rect::new(r.x + 20 + w, r.y + 12, w, 58)]
    }
    fn quick_toggles(r: Rect) -> [(Rect, &'static str); 6] {
        let w = (r.w - 24 - 12) / 3;
        std::array::from_fn(|i| (Rect::new(r.x + 12 + i as i32 % 3 * (w + 6), r.y + 78 + i as i32 / 3 * 36, w, 30), TOGGLES[i]))
    }
    /// Brightness (if it can be set), volume, what plays: their places.
    fn quick_rows(&self, r: Rect) -> (Option<Rect>, Rect, Rect, Option<Rect>, i32) {
        let mut y = r.y + 78 + 2 * 36 + 8;
        let light = tune::light().is_some().then(|| {
            let q = Rect::new(r.x + 12, y + 20, r.w - 24, 22);
            y += 50;
            q
        });
        let vol = Rect::new(r.x + 12, y + 20, r.w - 24, 22);
        let mute = Rect::new(r.right() - 70, y - 2, 58, 22);
        y += 50;
        let play = self.now_playing().map(|_| {
            let q = Rect::new(r.x + 12, y, r.w - 24, 38);
            y += 46;
            q
        });
        (light, vol, mute, play, y)
    }
    fn play_keys(q: Rect) -> [(Rect, Extra, &'static str); 3] {
        std::array::from_fn(|i| (Rect::new(q.right() - 3 * 40 + i as i32 * 40, q.y + 5, 36, 28), [Extra::Before, Extra::Play, Extra::Next][i], ["|<", "||", ">|"][i]))
    }
    fn quick_back(r: Rect) -> Rect {
        Rect::new(r.x + 10, r.y + 10, 34, 28)
    }
    fn quick_switch(r: Rect) -> Rect {
        Rect::new(r.right() - 60, r.y + 13, 46, 22)
    }
    fn quick_list_at(r: Rect, i: usize, pass_at: Option<usize>) -> Rect {
        let extra = if pass_at.is_some_and(|p| i > p) { 42 } else { 0 };
        Rect::new(r.x + 10, r.y + 50 + i as i32 * QROW + extra, r.w - 20, QROW - 2)
    }
    fn quick_footer(r: Rect) -> Rect {
        Rect::new(r.x + 12, r.bottom() - 40, r.w - 24, 28)
    }
    fn quick_rows_shown(r: Rect) -> usize {
        ((r.h - 50 - 70) / QROW).max(1) as usize
    }

    // --- light ---------------------------------------------------------------------------------------
    fn light_at_x(&mut self, x: i32) {
        let r = self.quick_rect();
        let Some(q) = self.quick_rows(r).0 else { return };
        // (down to 0: the darkest the screen goes while it is on; the keys go on to off)
        let v = ((x - q.x) * 100 / q.w.max(1)).clamp(0, 100);
        self.light_at = Some((v, Instant::now()));
        self.wish_light("light", v);
        self.hurt_pop();
    }

    // --- drawing ---------------------------------------------------------------------------------------
    fn draw_quick(&self, c: &mut Canvas, r: Rect, l: &Look) {
        match self.quick.page {
            QPage::Main => self.draw_quick_main(c, r, l),
            QPage::Wifi => self.draw_quick_wifi(c, r, l),
            QPage::Bt => self.draw_quick_bt(c, r, l),
        }
    }
    fn quick_tile(&self, c: &mut Canvas, q: Rect, icon: &str, title: &str, sub: &str, on: bool, l: &Look) {
        let (ground, ink) = if on { (l.accent, l.on_accent) } else { (mix(l.panel, l.text, 40), l.text) };
        c.chip(q, ground);
        icons::draw(c, q.x + 10, q.y + 13, 2, icon, "", "system");
        c.text_fit(q.x + 50, q.y + 12, q.w - 80, title, ink);
        c.text_fit(q.x + 50, q.y + 31, q.w - 80, sub, if on { ink } else { l.dim });
        // the way to its page
        let a = Rect::new(q.right() - 26, q.y, 26, q.h);
        c.fill(Rect::new(a.x, q.y + 10, 1, q.h - 20), mix(ground, ink, 60));
        for i in 0..5 {
            c.fill(Rect::new(a.x + 10 + i, a.y + q.h / 2 - 5 + i, 2, 1), ink);
            c.fill(Rect::new(a.x + 10 + i, a.y + q.h / 2 + 5 - i, 2, 1), ink);
        }
    }
    fn draw_quick_main(&self, c: &mut Canvas, r: Rect, l: &Look) {
        let [wt, bt] = Desk::quick_tiles(r);
        let (wsub, won) = match &self.quick.wifi {
            None => ("Looking…".to_string(), false),
            Some(w) if w.state == "NONE" => ("No adapter".into(), false),
            Some(w) if w.state == "OFF" => ("Off".into(), false),
            Some(w) if w.now.is_empty() => ("Not connected".into(), true),
            Some(w) => (w.now.clone(), true),
        };
        self.quick_tile(c, wt, "Settings:Wi-Fi", "Wi-Fi", &wsub, won, l);
        let (bsub, bon) = match &self.quick.bt {
            None => ("Looking…".to_string(), false),
            Some(b) if b.state == "NONE" => ("No adapter".into(), false),
            Some(b) if b.state == "OFF" => ("Off".into(), false),
            Some(b) => match b.devs.iter().filter(|d| d.now).count() {
                0 => ("On".into(), true),
                1 => (b.devs.iter().find(|d| d.now).map_or(String::new(), |d| d.name.clone()), true),
                n => (format!("{} connected", n), true),
            },
        };
        self.quick_tile(c, bt, "Settings:Bluetooth", "Bluetooth", &bsub, bon, l);
        for (q, t) in Desk::quick_toggles(r) {
            let on = match t {
                "Night light" => self.warm > 0,
                "Dark" => crate::look::is_dark(l),
                "Full resolution" => self.settings.get("detail", "pixels") == "fine",
                "Do not disturb" => self.set_on("quiet"),
                _ => false,
            };
            // a sign and the words, as everywhere else
            button(c, q, "", l, on);
            let sign = match t {
                "Do not disturb" => "Settings:Notes",
                "Dark" => "Settings:Night",
                "Night light" => "Settings:Light",
                "Show on TV" => "mb:cast",
                "Screenshot" => "Camera",
                _ => "Settings:Screen",
            };
            crate::icons::draw(c, q.x + 8, q.y + (q.h - 16) / 2, 1, sign, "", "system");
            c.text_fit(q.x + 29, q.y + (q.h - 15) / 2, q.w - 34, t, if on { l.on_accent } else { l.text });
        }
        let [_, _, up, vol, _] = &self.status;
        let (light, volq, mute, play, y) = self.quick_rows(r);
        if let Some(q) = light {
            let v = self.light_at.filter(|x| x.1.elapsed() < Duration::from_secs(3)).map(|x| x.0).or_else(tune::light).unwrap_or(100);
            c.text(q.x + 2, q.y - 20, "Brightness", l.dim);
            c.text(q.right() - text_width(&format!("{}%", v)), q.y - 20, &format!("{}%", v), l.text);
            meter(c, q, v, 100, l);
        }
        let v = vol.parse::<i32>().ok();
        let out = if self.quick.output.is_empty() { String::new() } else { format!("  ·  {}", self.quick.output) };
        c.text_fit(volq.x + 2, volq.y - 20, mute.x - volq.x - 10, &format!("Volume{}", out), l.dim);
        button(c, mute, if v.is_none() && !vol.is_empty() { "Muted" } else { "Mute" }, l, v.is_none() && !vol.is_empty());
        if vol.is_empty() {
            c.text(volq.x + 2, volq.y + 3, "No sound card", l.dim);
        } else {
            meter(c, volq, v.unwrap_or(0), 100, l);
        }
        if let (Some(q), Some((_, title, on))) = (play, self.now_playing()) {
            well(c, q, l);
            c.text_fit(q.x + 10, q.y + 11, q.w - 140, &title, l.text);
            for (k, e, t) in Desk::play_keys(q) {
                button(c, k, if e == Extra::Play && !on { ">" } else { t }, l, false);
            }
        }
        let bat = &self.status[1];
        let line = match (bat.is_empty(), up.is_empty()) {
            (false, true) => format!("Battery {}{}", bat.trim_end_matches('+'), if bat.ends_with('+') { ", charging" } else { "" }),
            (false, false) => format!("Battery {}{}   ·   Update ready", bat.trim_end_matches('+'), if bat.ends_with('+') { ", charging" } else { "" }),
            (true, false) => "Update ready".into(),
            _ => String::new(),
        };
        c.text_fit(r.x + 14, y, r.w - 28, &line, l.dim);
        c.fill(Rect::new(r.x + 12, r.bottom() - 56, r.w - 24, 1), mix(l.panel, l.dim, 80));
        for (q, (t, _)) in Desk::power_rects(r).into_iter().zip(&POWER) {
            button(c, q, t, l, false);
        }
    }
    fn quick_head(&self, c: &mut Canvas, r: Rect, title: &str, on: Option<bool>, l: &Look) {
        let b = Desk::quick_back(r);
        button(c, b, "", l, false);
        for i in 0..6 {
            c.fill(Rect::new(b.x + 13 + i, b.y + 13 - i, 2, 2), l.text);
            c.fill(Rect::new(b.x + 13 + i, b.y + 13 + i, 2, 2), l.text);
        }
        c.text_big(r.x + 54, r.y + 12, title, l.text, 1);
        if let Some(on) = on {
            let k = Desk::quick_switch(r);
            c.round(k, 10, if on { l.accent } else { mix(l.panel, l.text, 80) });
            c.round(Rect::new(if on { k.right() - 20 } else { k.x + 2 }, k.y + 2, 18, 18), 8, if on { l.on_accent } else { l.panel });
        }
        c.fill(Rect::new(r.x + 12, r.y + 44, r.w - 24, 1), mix(l.panel, l.dim, 80));
    }
    fn quick_foot(&self, c: &mut Canvas, r: Rect, label: &str, l: &Look) {
        let say = if !self.quick.busy.is_empty() { format!("{}…", self.quick.busy) } else { self.quick.said.clone() };
        c.text_fit(r.x + 14, r.bottom() - 64, r.w - 28, &say, if self.quick.busy.is_empty() { l.dim } else { l.accent });
        button(c, Desk::quick_footer(r), label, l, false);
    }
    fn draw_quick_wifi(&self, c: &mut Canvas, r: Rect, l: &Look) {
        let w = self.quick.wifi.clone().unwrap_or_default();
        self.quick_head(c, r, "Wi-Fi", (w.state != "NONE").then_some(w.state == "ON"), l);
        let pass_at = self.quick.pass.as_ref().and_then(|(s, _)| w.nets.iter().position(|n| n.ssid == *s));
        match w.state.as_str() {
            "NONE" => c.text(r.x + 16, r.y + 60, "This computer has no Wi-Fi adapter.", l.dim),
            "OFF" => c.text(r.x + 16, r.y + 60, "Wi-Fi is off.", l.dim),
            "" => c.text(r.x + 16, r.y + 60, "Looking…", l.dim),
            _ if w.nets.is_empty() => c.text(r.x + 16, r.y + 60, "Looking for networks…", l.dim),
            _ => 0,
        };
        if w.state == "ON" {
            for (i, n) in w.nets.iter().enumerate().take(Desk::quick_rows_shown(r) - usize::from(pass_at.is_some())) {
                let q = Desk::quick_list_at(r, i, pass_at);
                if n.now {
                    c.chip(q, mix(l.panel, l.accent, 90));
                }
                let b = bars(n.dbm);
                for k in 0..4 {
                    c.fill(Rect::new(q.x + 8 + k * 4, q.y + 21 - k * 4, 3, 4 + k * 4), if k < b { l.text } else { mix(l.panel, l.dim, 90) });
                }
                c.text_fit(q.x + 34, q.y + 7, q.w - 120, &n.ssid, l.text);
                let tag = if n.now { "Connected" } else if n.secured && !n.known { "Password" } else if n.known { "Known" } else { "Open" };
                c.text(q.right() - 8 - text_width(tag), q.y + 7, tag, l.dim);
                if Some(i) == pass_at {
                    if let Some((_, f)) = &self.quick.pass {
                        let fq = Rect::new(q.x + 30, q.bottom() + 6, q.w - 30 - 76, 30);
                        f.draw(c, fq, l, true);
                        if f.get().is_empty() {
                            c.text(fq.x + 8, fq.y + 7, "The password", l.dim);
                        }
                        button(c, Rect::new(fq.right() + 6, fq.y, 70, 30), "Join", l, true);
                    }
                }
            }
        }
        self.quick_foot(c, r, "Wi-Fi settings…", l);
    }
    fn draw_quick_bt(&self, c: &mut Canvas, r: Rect, l: &Look) {
        let b = self.quick.bt.clone().unwrap_or_default();
        self.quick_head(c, r, "Bluetooth", (b.state != "NONE" && !b.state.is_empty()).then_some(b.state == "ON"), l);
        match b.state.as_str() {
            "NONE" => c.text(r.x + 16, r.y + 60, "This computer has no Bluetooth.", l.dim),
            "OFF" => c.text(r.x + 16, r.y + 60, "Bluetooth is off.", l.dim),
            "" => c.text(r.x + 16, r.y + 60, "Looking…", l.dim),
            _ if b.devs.is_empty() => c.text(r.x + 16, r.y + 60, "Nothing paired yet.", l.dim),
            _ => 0,
        };
        if b.state == "ON" {
            for (i, d) in b.devs.iter().enumerate().take(Desk::quick_rows_shown(r)) {
                let q = Desk::quick_list_at(r, i, None);
                if d.now {
                    c.chip(q, mix(l.panel, l.accent, 90));
                }
                if d.audio {
                    // headphones: a band and two cups
                    c.frame(Rect::new(q.x + 9, q.y + 8, 14, 8), 1, l.text);
                    c.fill(Rect::new(q.x + 7, q.y + 14, 4, 8), l.text);
                    c.fill(Rect::new(q.x + 21, q.y + 14, 4, 8), l.text);
                }
                crate::words::raw(|| c.text_fit(q.x + 34, q.y + 7, q.w - 140, &d.name, l.text));
                let tag = if d.now { "Connected" } else { "Not connected" };
                c.text(q.right() - 8 - text_width(tag), q.y + 7, tag, l.dim);
            }
        }
        self.quick_foot(c, r, "Pair a new device…", l);
    }

    // --- the mouse and keys -------------------------------------------------------------------------
    fn quick_pressed(&mut self, x: i32, y: i32) {
        let r = self.quick_rect();
        match self.quick.page {
            QPage::Main => self.quick_main_pressed(r, x, y),
            page => {
                if Desk::quick_back(r).contains(x, y) {
                    self.quick.page = QPage::Main;
                    self.quick.pass = None;
                    return self.hurt_pop();
                }
                if Desk::quick_footer(r).contains(x, y) {
                    self.end_pop();
                    return self.start(if page == QPage::Wifi { "Settings:Wi-Fi" } else { "Settings:Bluetooth" });
                }
                if Desk::quick_switch(r).contains(x, y) {
                    return self.quick_power(page);
                }
                if page == QPage::Wifi { self.quick_wifi_pressed(r, x, y) } else { self.quick_bt_pressed(r, x, y) }
            }
        }
    }
    /// Wi-Fi or Bluetooth on or off.
    fn quick_power(&mut self, page: QPage) {
        let (on, name) = match page {
            QPage::Wifi => (self.quick.wifi.as_ref().is_some_and(|w| w.state == "ON"), "wifi-power"),
            _ => (self.quick.bt.as_ref().is_some_and(|b| b.state == "ON"), "bt-power"),
        };
        let what = if on { "Switching it off" } else { "Switching it on" };
        self.quick_do(&[name, if on { "off" } else { "on" }], None, what.into());
    }
    fn quick_main_pressed(&mut self, r: Rect, x: i32, y: i32) {
        if let Some(i) = Desk::power_rects(r).iter().position(|q| q.contains(x, y)) {
            return self.power_button(i);
        }
        let [wt, bt] = Desk::quick_tiles(r);
        for (q, page) in [(wt, QPage::Wifi), (bt, QPage::Bt)] {
            if !q.contains(x, y) {
                continue;
            }
            // the arrow opens its page, the rest switches it on and off
            if x >= q.right() - 26 {
                self.quick.page = page;
                self.quick.scanned = None;
                self.quick_refresh();
                self.hurt_all();
            } else {
                self.quick_power(page);
            }
            return;
        }
        if let Some((_, what)) = Desk::quick_toggles(r).into_iter().find(|(q, _)| q.contains(x, y)) {
            match what {
                "Night light" => self.act(Do::Night),
                "Dark" => self.change("mode", if crate::look::is_dark(&self.look) { "light" } else { "dark" }),
                "Full resolution" => self.change("detail", if self.settings.get("detail", "pixels") == "fine" { "pixels" } else { "fine" }),
                "Do not disturb" => self.change("quiet", if self.set_on("quiet") { "0" } else { "1" }),
                "Screenshot" => {
                    self.end_pop();
                    self.act(Do::Shot);
                }
                _ => {
                    self.end_pop();
                    self.start("mb:cast");
                }
            }
            return self.hurt_pop();
        }
        let (light, volq, mute, play, _) = self.quick_rows(r);
        if mute.contains(x, y) {
            return self.volume("mute");
        }
        if let Some(q) = light.filter(|q| (q.y - 4..q.bottom() + 4).contains(&y)) {
            self.drag = Some(Drag::Light);
            return self.light_at_x(x.max(q.x));
        }
        if (volq.y - 4..volq.bottom() + 4).contains(&y) {
            self.drag = Some(Drag::Volume);
            return self.volume_at(x);
        }
        if let Some(q) = play {
            if let Some((_, e, _)) = Desk::play_keys(q).into_iter().find(|(k, _, _)| k.contains(x, y)) {
                self.media(e);
                self.hurt_pop();
            } else if q.contains(x, y) {
                // (the title: its window)
                if let Some((id, _, _)) = self.now_playing() {
                    self.end_pop();
                    self.act(Do::Focus(id));
                }
            }
        }
    }
    fn quick_wifi_pressed(&mut self, r: Rect, x: i32, y: i32) {
        let Some(w) = self.quick.wifi.clone().filter(|w| w.state == "ON") else { return };
        let pass_at = self.quick.pass.as_ref().and_then(|(s, _)| w.nets.iter().position(|n| n.ssid == *s));
        if let Some(p) = pass_at {
            let q = Desk::quick_list_at(r, p, pass_at);
            let fq = Rect::new(q.x + 30, q.bottom() + 6, q.w - 30 - 76, 30);
            if Rect::new(fq.right() + 6, fq.y, 70, 30).contains(x, y) {
                return self.quick_join_typed();
            }
            if fq.contains(x, y) {
                if let Some((_, f)) = &mut self.quick.pass {
                    f.click(x - fq.x, fq.w);
                }
                return self.hurt_pop();
            }
        }
        let shown = Desk::quick_rows_shown(r) - usize::from(pass_at.is_some());
        let Some(n) = (0..w.nets.len().min(shown)).find(|i| Desk::quick_list_at(r, *i, pass_at).contains(x, y)).map(|i| w.nets[i].clone()) else { return };
        if n.now {
            return;
        }
        if n.secured && !n.known {
            let mut f = Field::new("");
            f.hidden = true;
            self.quick.pass = Some((n.ssid, f));
            self.quick.said.clear();
            return self.hurt_pop();
        }
        self.quick.pass = None;
        self.quick_do(&["wifi-join", &n.ssid], Some(String::new()), format!("Joining {}", n.ssid));
    }
    fn quick_join_typed(&mut self) {
        let Some((ssid, f)) = self.quick.pass.take() else { return };
        let pw = f.get();
        if pw.chars().count() < 8 {
            self.quick.said = "A Wi-Fi password has at least 8 characters.".into();
            self.quick.pass = Some((ssid, f));
            return self.hurt_pop();
        }
        self.quick_do(&["wifi-join", &ssid], Some(pw), format!("Joining {}", ssid));
    }
    fn quick_bt_pressed(&mut self, r: Rect, x: i32, y: i32) {
        let Some(b) = self.quick.bt.clone().filter(|b| b.state == "ON") else { return };
        let Some(d) = (0..b.devs.len().min(Desk::quick_rows_shown(r))).find(|i| Desk::quick_list_at(r, *i, None).contains(x, y)).map(|i| b.devs[i].clone()) else { return };
        if d.now {
            self.quick_do(&["bt-disconnect", &d.mac], None, format!("Disconnecting {}", d.name));
        } else {
            self.quick_do(&["bt-connect", &d.mac], None, format!("Connecting {}", d.name));
        }
    }
    /// A key while it is open; true if it was used.
    fn quick_key(&mut self, k: &Key) -> bool {
        if let Some((_, f)) = &mut self.quick.pass {
            match k.sym {
                Sym::Enter => self.quick_join_typed(),
                Sym::Esc => self.quick.pass = None,
                _ => {
                    f.key(k);
                }
            }
            self.hurt_pop();
            return true;
        }
        match (self.quick.page, k.sym) {
            (QPage::Main, Sym::Left) => self.volume_step(-5),
            (QPage::Main, Sym::Right) => self.volume_step(5),
            (QPage::Wifi | QPage::Bt, Sym::Esc | Sym::Backspace) => {
                self.quick.page = QPage::Main;
                self.hurt_all();
            }
            _ => return false,
        }
        true
    }
}
