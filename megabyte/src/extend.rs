// (Part of desk.rs.) Extend Notch: what plays, Focus, a shelf for files,
// volume and brightness, at a Mac's notch (or as a small black shape at the
// top of other screens, while something goes on). Point at it and it grows
// into a panel: Home (what plays, the time, the next appointment), Shelf
// (files dropped on it from the desktop) and Focus (a timer that keeps the
// messages quiet). A green or an orange dot says that the camera or the
// microphone is in use, a line along its edge how far an update is.
//
// It moves as springs do (the response and damping of the notch extension
// Ledge), in pixels: its corners in steps, what is in it comes and goes
// dithered.

/// Beside the notch, for what goes on; the open panel.
const EXT_SIDE: i32 = 44;
const EXT_W: i32 = 500;
const EXT_H: i32 = 164;
const EXT_PAGES: [&str; 3] = ["Home", "Shelf", "Focus"];

#[derive(Default)]
pub struct Extend {
    open: bool,
    /// When it last opened or closed.
    turned: Option<Instant>,
    hover: Option<Instant>,
    leave: Option<Instant>,
    page: usize,
    page_at: Option<Instant>,
    /// Volume or brightness: what, how much, the level it had, since when.
    hud: Option<(&'static str, i32, i32, Instant)>,
    /// Focus: since when, for how many minutes, whether "Do not disturb" was on before.
    focus: Option<(Instant, u32, bool)>,
    shelf: Option<Vec<PathBuf>>,
    camera: Option<String>,
    mic: bool,
    looked: Option<Instant>,
    apt: Option<(String, String)>,
    apt_at: Option<Instant>,
    update: Option<(i32, String)>,
    /// How wide it is beside the notch: from, to, since when.
    side: (i32, i32, Option<Instant>),
    drawn: Rect,
    hits: Vec<(Rect, ExtHit)>,
}

#[derive(Clone, Debug, PartialEq)]
enum ExtHit {
    Page(usize),
    Media(Extra),
    Music,
    File(usize),
    Focus,
    Calendar,
}

/// A spring's way from 0 to 1 (as SwiftUI's: how long one swing takes, how
/// damped it is): over 1 for a moment, then still.
fn spring(t: f32, response: f32, damping: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let w = std::f32::consts::TAU / response;
    let z = damping.clamp(0.05, 0.999);
    let wd = w * (1.0 - z * z).sqrt();
    1.0 - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin())
}
fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}
/// On whole steps of two pixels, as all round things here.
fn even(v: f32) -> i32 {
    (v / 2.0).round() as i32 * 2
}

impl Desk {
    /// Where its heart is: the notch, or a place at the top of the first screen.
    fn extend_anchor(&self) -> Option<Rect> {
        if !self.set_on("extend") || self.lock.is_some() || self.saver.is_some() {
            return None;
        }
        if !self.notch.empty() {
            let b = self.band();
            return Some(if b > 0 { Rect::new(self.notch.x, 0, self.notch.w, b) } else { self.notch });
        }
        let s = self.screens()[0];
        Some(Rect::new(s.x + s.w / 2 - 80, s.y, 160, 26))
    }

    /// What goes on, for beside the notch: on the left, on the right.
    fn extend_live(&self) -> Option<(&'static str, String)> {
        let e = &self.extend;
        if let Some((p, _)) = &e.update {
            return Some(("Settings:Update", format!("{}%", p)));
        }
        if let Some((since, min, _)) = e.focus {
            let left = (min as u64 * 60).saturating_sub(since.elapsed().as_secs());
            return Some(("Settings:Clock", format!("{}:{:02}", left / 60, left % 60)));
        }
        if self.now_playing().is_some_and(|p| p.2) {
            return Some(("mb:music", String::new()));
        }
        if e.camera.is_some() || e.mic {
            return Some(("", String::new()));
        }
        None
    }

    /// Its shape now: closed (wider while something goes on, lower with a
    /// level), opening or open.
    fn extend_rect(&self) -> Option<Rect> {
        let a = self.extend_anchor()?;
        let e = &self.extend;
        let now = Instant::now();
        let (from, to, since) = e.side;
        let side = from as f32 + (to - from) as f32 * since.map_or(1.0, |t| spring(now.duration_since(t).as_secs_f32(), 0.4, 0.75));
        let hud = e.hud.as_ref().map_or(0.0, |h| 24.0 * spring(now.duration_since(h.3).as_secs_f32(), 0.45, 0.68));
        // (on a screen without a notch it is there only while something goes on)
        if self.notch.empty() && to == 0 && side < 1.0 && hud < 1.0 && !e.open && e.turned.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
            return None;
        }
        let closed = Rect::new(a.x - even(side.max(0.0)), a.y, a.w + 2 * even(side.max(0.0)), a.h + even(hud));
        let p = match e.turned {
            Some(t) => {
                let s = spring(now.duration_since(t).as_secs_f32(), 0.36, 0.78);
                if e.open { s } else { 1.0 - s }
            }
            None => 0.0,
        };
        if p <= 0.001 {
            return Some(closed);
        }
        let w = self.size.0;
        let open = Rect::new((a.x + a.w / 2 - EXT_W / 2).clamp(0, (w - EXT_W).max(0)), a.y, EXT_W.min(w), a.h + EXT_H);
        let mix = |c: i32, o: i32| even(c as f32 + (o - c) as f32 * p);
        Some(Rect::new(mix(closed.x, open.x), a.y, mix(closed.w, open.w).max(closed.w.min(open.w) / 2), mix(closed.h, open.h).max(a.h)))
    }

    /// Whether it is moving (frames come quickly then).
    fn extend_moves(&self) -> bool {
        let e = &self.extend;
        e.turned.is_some_and(|t| t.elapsed() < Duration::from_millis(900))
            || e.side.2.is_some_and(|t| t.elapsed() < Duration::from_millis(900))
            || e.hud.is_some()
            || e.page_at.is_some_and(|t| t.elapsed() < Duration::from_millis(500))
    }

    /// The pointer moved: does it point at it?
    fn extend_moved(&mut self, x: i32, y: i32) {
        let Some(a) = self.extend_anchor() else { return };
        let over = match self.extend_rect() {
            Some(r) => r.inset(-6).contains(x, y),
            None => y < a.bottom() + 2 && x >= a.x - 30 && x < a.right() + 30,
        };
        let e = &mut self.extend;
        if over {
            e.leave = None;
            if !e.open && e.hover.is_none() {
                e.hover = Some(Instant::now());
            }
        } else {
            e.hover = None;
            if e.open && e.leave.is_none() {
                e.leave = Some(Instant::now());
            }
        }
    }

    fn extend_turn(&mut self, open: bool) {
        let e = &mut self.extend;
        if e.open == open {
            return;
        }
        e.open = open;
        // (a spring that turns back starts from where it is)
        e.turned = Some(Instant::now());
        e.hover = None;
        e.leave = None;
        if open {
            e.apt_at = None;
        }
    }

    /// A click: true if it was for it.
    fn extend_pressed(&mut self, x: i32, y: i32, b: u8) -> bool {
        if !self.extend.open || !self.extend_rect().is_some_and(|r| r.contains(x, y)) {
            return false;
        }
        let Some((_, hit)) = self.extend.hits.iter().find(|(r, _)| r.contains(x, y)).cloned() else { return true };
        match hit {
            ExtHit::Page(i) => {
                if self.extend.page != i {
                    self.extend.page = i;
                    self.extend.page_at = Some(Instant::now());
                }
            }
            ExtHit::Media(m) => self.media(m),
            ExtHit::Music => self.start("mb:music"),
            ExtHit::Calendar => self.start("mb:calendar"),
            ExtHit::File(i) => {
                let shelf = self.shelf();
                if let Some(p) = shelf.get(i).cloned() {
                    if b == 3 {
                        // (the right button takes it off the shelf; the file stays)
                        let mut v = shelf;
                        v.remove(i);
                        self.keep_shelf(v);
                    } else {
                        self.extend_turn(false);
                        self.open(&p, false);
                    }
                }
            }
            ExtHit::Focus => self.focus_toggle(),
        }
        self.hurt(self.extend.drawn.inset(-SHADOW));
        true
    }

    fn focus_toggle(&mut self) {
        match self.extend.focus.take() {
            Some((_, _, quiet)) => {
                self.change("quiet", if quiet { "1" } else { "0" });
            }
            None => {
                let min = self.setting("extend_focus").clamp(1, 240) as u32;
                let quiet = self.set_on("quiet");
                self.extend.focus = Some((Instant::now(), min, quiet));
                self.change("quiet", "1");
                tones::play("up");
            }
        }
        self.extend_side();
    }

    /// The files on the shelf (~/.config/megabyte/shelf).
    fn shelf(&mut self) -> Vec<PathBuf> {
        if self.extend.shelf.is_none() {
            let v = std::fs::read_to_string(home().join(".config/megabyte/shelf")).unwrap_or_default().lines().map(PathBuf::from).filter(|p| p.exists()).collect();
            self.extend.shelf = Some(v);
        }
        self.extend.shelf.clone().unwrap_or_default()
    }
    fn keep_shelf(&mut self, v: Vec<PathBuf>) {
        let f = home().join(".config/megabyte/shelf");
        let _ = std::fs::create_dir_all(f.parent().unwrap_or(Path::new("/")));
        let _ = std::fs::write(&f, v.iter().map(|p| format!("{}\n", p.display())).collect::<String>());
        self.extend.shelf = Some(v);
    }
    /// A file from the desktop let go on it: onto the shelf. True if it was.
    fn extend_drop(&mut self, p: &Path) -> bool {
        let (x, y) = self.pointer;
        let Some(a) = self.extend_anchor() else { return false };
        let at = self.extend_rect().map_or(a, |r| r.or(a)).inset(-20);
        if !at.contains(x, y) {
            return false;
        }
        let mut v = self.shelf();
        if !v.iter().any(|q| q == p) {
            v.push(p.to_path_buf());
            v.truncate(12);
        }
        self.keep_shelf(v);
        tones::play("drop");
        (self.extend.page, self.extend.page_at) = (1, Some(Instant::now()));
        self.extend_turn(true);
        true
    }

    /// Volume or brightness: at the notch, instead of a note. True if it is shown there.
    fn extend_hud(&mut self, title: &str, text: &str) -> bool {
        if !self.set_on("extend_hud") || self.extend_anchor().is_none() {
            return false;
        }
        let what = match title { "Volume" => "Volume", "Brightness" => "Brightness", "Keyboard light" => "Keyboard light", _ => return false };
        let n: i32 = text.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0).clamp(0, 100);
        let n = if text.to_lowercase().contains("mute") { 0 } else { n };
        let e = &mut self.extend;
        // (still there: only the level moves; else it comes down as a spring)
        e.hud = match e.hud.take() {
            Some((w, now, _, since)) if w == what => Some((what, n, now, since)),
            _ => Some((what, n, n, Instant::now())),
        };
        self.extend.looked = None;
        self.hurt(self.extend.drawn.inset(-SHADOW));
        true
    }

    /// What goes on changed: the shape grows or shrinks as a spring.
    fn extend_side(&mut self) {
        let to = if self.extend_live().is_some() { EXT_SIDE } else { 0 };
        let e = &mut self.extend;
        if e.side.1 != to {
            let now = e.side.2.map_or(e.side.1 as f32, |t| e.side.0 as f32 + (e.side.1 - e.side.0) as f32 * spring(t.elapsed().as_secs_f32(), 0.4, 0.75));
            e.side = (now as i32, to, Some(Instant::now()));
        }
    }

    fn extend_tick(&mut self) {
        let Some(a) = self.extend_anchor() else {
            if !self.extend.drawn.empty() {
                self.hurt(self.extend.drawn.inset(-SHADOW));
                self.extend.drawn = Rect::default();
            }
            return;
        };
        let now = Instant::now();
        // open after a moment of pointing, close a moment after leaving
        if self.extend.hover.is_some_and(|t| now.duration_since(t) > Duration::from_millis(180)) {
            self.extend_turn(true);
        }
        if self.extend.leave.is_some_and(|t| now.duration_since(t) > Duration::from_millis(260)) {
            self.extend_turn(false);
        }
        if self.extend.hud.as_ref().is_some_and(|h| now.duration_since(h.3) > Duration::from_millis(1600)) {
            self.extend.hud = None;
        }
        // what goes on, now and then
        if self.extend.looked.is_none_or(|t| now.duration_since(t) > Duration::from_secs(2)) {
            self.extend.looked = Some(now);
            self.extend.update = std::fs::read_to_string("/run/kilobyte-update.progress").ok().and_then(|t| {
                let (n, w) = t.trim().split_once(' ')?;
                Some((n.parse().ok()?, w.to_string()))
            });
            if self.set_on("extend_privacy") {
                self.extend.camera = camera_user();
                self.extend.mic = microphone_on();
            } else {
                (self.extend.camera, self.extend.mic) = (None, false);
            }
            if self.extend.apt_at.is_none_or(|t| now.duration_since(t) > Duration::from_secs(60)) {
                self.extend.apt_at = Some(now);
                self.extend.apt = crate::apps::next_appointment();
            }
        }
        // Focus is over
        if let Some((since, min, quiet)) = self.extend.focus {
            if since.elapsed() >= Duration::from_secs(min as u64 * 60) {
                self.extend.focus = None;
                self.change("quiet", if quiet { "1" } else { "0" });
                self.note("Focus", &format!("{} minutes are over: time for a break.", min), 8);
                tones::play("important");
            }
        }
        self.extend_side();
        // where it is now, and was: both drawn again while it moves or something in it does
        let r = self.extend_rect().unwrap_or(a);
        let ticking = self.extend.focus.is_some() || self.now_playing().is_some_and(|p| p.2) || self.extend.update.is_some();
        if r != self.extend.drawn || self.extend_moves() || (ticking && (self.extend.open || r != a)) {
            self.hurt(self.extend.drawn.inset(-SHADOW));
            self.hurt(r.inset(-SHADOW));
            self.extend.drawn = r;
        }
    }

    /// Over everything: its shape, black around the notch, and what is in it.
    fn draw_extend(&mut self, c: &mut Canvas, l: &Look) {
        let Some(a) = self.extend_anchor() else { return };
        let Some(r) = self.extend_rect() else { return };
        if !r.inset(-SHADOW).hits(c.clip()) {
            return;
        }
        self.extend.hits.clear();
        let now = Instant::now();
        let open_p = match self.extend.turned {
            Some(t) => {
                let s = spring(now.duration_since(t).as_secs_f32(), 0.36, 0.78);
                if self.extend.open { s } else { 1.0 - s }
            }
            None => 0.0,
        };
        if open_p > 0.05 {
            c.shadow(r, 10, SHADOW, l.line);
        }
        notch_shape(c, r, 0x000000);
        let ink = 0xf2eef8;
        let dim = 0x9a94a8;
        // closed: what goes on, beside the notch
        if let Some((sign, text)) = self.extend_live() {
            if open_p < 0.3 && r.w > a.w + 20 {
                let y = a.y + (a.h - 16) / 2;
                if !sign.is_empty() {
                    icons::draw(c, r.x + 12, y, 1, sign, "", "system");
                }
                if self.now_playing().is_some_and(|p| p.2) && text.is_empty() {
                    // the bars of what plays, block by block
                    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| (d.as_millis() % 100_000) as f32 / 1000.0);
                    for k in 0..4 {
                        let h = 4 + even((((t * 6.0 + k as f32 * 1.7).sin() * 0.5 + 0.5) * 10.0) as f32);
                        c.fill(Rect::new(r.right() - 34 + k * 6, y + 14 - h, 4, h), l.accent);
                    }
                } else {
                    c.text(r.right() - 12 - text_width(&text), y + 1, &text, ink);
                }
            }
        }
        // the dots of the camera and the microphone
        let dot = |c: &mut Canvas, x: i32, col: Color| c.fill(Rect::new(x, a.y + a.h / 2 - 2, 4, 4), col);
        if self.extend.camera.is_some() {
            dot(c, r.x + 4, 0x3fd25a);
        } else if self.extend.mic {
            dot(c, r.x + 4, 0xf0a030);
        }
        // a line along its edge: how far an update or Focus is
        let share = if let Some((p, _)) = &self.extend.update {
            Some(*p as f32 / 100.0)
        } else {
            self.extend.focus.map(|(since, min, _)| 1.0 - since.elapsed().as_secs_f32() / (min as f32 * 60.0))
        };
        if let Some(f) = share.filter(|_| open_p < 0.5) {
            let w = even((r.w - 16) as f32 * f.clamp(0.0, 1.0));
            c.fill(Rect::new(r.x + 8, r.bottom() - 3, r.w - 16, 2), 0x2a2832);
            c.fill(Rect::new(r.x + 8, r.bottom() - 3, w, 2), l.accent);
        }
        // volume or brightness: a row below, its level easing to where it is
        if let Some((what, to, from, since)) = self.extend.hud.clone() {
            if open_p < 0.3 && r.h > a.h + 10 {
                let k = ease_out(now.duration_since(since).as_secs_f32() / 0.2);
                let v = from as f32 + (to - from) as f32 * k;
                let y = a.bottom() + 2;
                let sign = match what { "Volume" => "mb:sound", "Brightness" => "Settings:Light", _ => "Settings:Keys" };
                icons::draw(c, r.x + 10, y, 1, sign, "", "system");
                let bar = Rect::new(r.x + 32, y + 6, r.w - 44, 6);
                c.fill(bar, 0x2a2832);
                c.fill(Rect::new(bar.x, bar.y, even(bar.w as f32 * v / 100.0), bar.h), ink);
            }
        }
        // open: the pages, coming in dithered
        if open_p > 0.55 {
            let p = Rect::new(r.x + 14, a.bottom() + 6, r.w - 28, r.bottom() - a.bottom() - 12);
            let old = c.push_clip(r);
            let mut tx = p.x;
            for (i, name) in EXT_PAGES.iter().enumerate() {
                let q = Rect::new(tx, p.y, text_width(name) + 18, 22);
                if i == self.extend.page {
                    c.chip(q, 0x2a2832);
                }
                c.text(q.x + 9, q.y + 4, name, if i == self.extend.page { ink } else { dim });
                self.extend.hits.push((q, ExtHit::Page(i)));
                tx = q.right() + 4;
            }
            let body = Rect::new(p.x, p.y + 30, p.w, p.h - 30);
            match self.extend.page {
                0 => self.extend_home(c, body, l, ink, dim),
                1 => self.extend_shelf(c, body, ink, dim),
                _ => self.extend_focus(c, body, l, ink, dim),
            }
            // (it comes as a dither: first one pixel of sixteen, then all of them)
            let come = ((open_p - 0.55) / 0.4).clamp(0.0, 1.0);
            let page = self.extend.page_at.map_or(1.0, |t| (now.duration_since(t).as_secs_f32() / 0.5).clamp(0.0, 1.0));
            let hide = (16.0 * (1.0 - come.min(page))) as u32;
            if hide > 0 {
                notch_rows(c, r, a.bottom(), |c, row| c.dither(row, 0x000000, hide));
            }
            c.set_clip(old);
        }
    }

    fn extend_home(&mut self, c: &mut Canvas, b: Rect, l: &Look, ink: Color, dim: Color) {
        let half = b.w / 2 - 8;
        match self.now_playing() {
            Some((_, title, on)) => {
                icons::draw(c, b.x, b.y + 2, 2, "mb:music", "", "media");
                c.text_fit(b.x + 42, b.y + 4, half - 42, &title, ink);
                c.text(b.x + 42, b.y + 20, if on { "Playing" } else { "Paused" }, dim);
                // back, play or pause, on: drawn in pixels
                for (k, m) in [Extra::Before, Extra::Play, Extra::Next].into_iter().enumerate() {
                    let q = Rect::new(b.x + 42 + k as i32 * 40, b.y + 44, 34, 26);
                    c.chip(q, 0x2a2832);
                    media_sign(c, q, m, on, ink);
                    self.extend.hits.push((q, ExtHit::Media(m)));
                }
            }
            None => {
                c.text(b.x, b.y + 4, "Nothing plays.", dim);
                let q = Rect::new(b.x, b.y + 26, 90, 26);
                c.chip(q, 0x2a2832);
                c.text_center(q, "Music", ink);
                self.extend.hits.push((q, ExtHit::Music));
            }
        }
        // the time, and what comes next
        let t = sys::now();
        let x = b.x + half + 16;
        let clock = if crate::look::twelve() { format!("{}:{:02}", (t.hour + 11) % 12 + 1, t.min) } else { format!("{:02}:{:02}", t.hour, t.min) };
        c.text_big(x, b.y, &clock, ink, 3);
        let line = match &self.extend.apt {
            Some((at, what)) => format!("{}  {}", at, what),
            None => "Nothing more today.".into(),
        };
        let q = Rect::new(x, b.y + 50, b.right() - x, 18);
        c.text_fit(q.x, q.y, q.w, &line, if self.extend.apt.is_some() { l.accent } else { dim });
        self.extend.hits.push((q, ExtHit::Calendar));
    }

    fn extend_shelf(&mut self, c: &mut Canvas, b: Rect, ink: Color, dim: Color) {
        let v = self.shelf();
        if v.is_empty() {
            c.text(b.x, b.y + 4, "Drop files here from the desktop:", dim);
            c.text(b.x, b.y + 22, "they wait on the shelf until you need them.", dim);
            return;
        }
        for (i, p) in v.iter().enumerate().take((b.w / 76).max(1) as usize) {
            let q = Rect::new(b.x + i as i32 * 76, b.y, 72, 62);
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            icons::draw(c, q.x + 20, q.y + 2, 2, icons::file_kind(&name, p.is_dir()), "", "");
            c.text_center(Rect::new(q.x, q.y + 38, q.w, 18), &crate::gfx::fit(&name, q.w), ink);
            self.extend.hits.push((q, ExtHit::File(i)));
        }
    }

    fn extend_focus(&mut self, c: &mut Canvas, b: Rect, l: &Look, ink: Color, dim: Color) {
        let (big, words, button) = match self.extend.focus {
            Some((since, min, _)) => {
                let left = (min as u64 * 60).saturating_sub(since.elapsed().as_secs());
                (format!("{}:{:02}", left / 60, left % 60), "Do not disturb is on until then.".to_string(), "Stop")
            }
            None => {
                let min = self.setting("extend_focus").clamp(1, 240);
                (format!("{}:00", min), format!("{} minutes of work, messages quiet.", min), "Start")
            }
        };
        c.text_big(b.x, b.y, &big, ink, 3);
        c.text(b.x, b.y + 50, &words, dim);
        let q = Rect::new(b.right() - 100, b.y + 6, 100, 30);
        c.chip(q, if self.extend.focus.is_some() { 0x2a2832 } else { l.accent });
        c.text_center(q, button, if self.extend.focus.is_some() { ink } else { l.on_accent });
        self.extend.hits.push((q, ExtHit::Focus));
    }
}

/// Black, as the notch is: the bottom corners round in steps, the top ones
/// flare out into the screen's edge a little, as a notch's do.
fn notch_shape(c: &mut Canvas, r: Rect, col: Color) {
    notch_rows(c, r, r.y, |c, row| c.fill(row, col));
}
/// Its rows from `from` down, each as wide as the shape is there.
fn notch_rows(c: &mut Canvas, r: Rect, from: i32, mut f: impl FnMut(&mut Canvas, Rect)) {
    const R: i32 = 10;
    const FLARE: i32 = 6;
    for y in from.max(r.y)..r.bottom() {
        let from_bottom = r.bottom() - 1 - y;
        let inset = if from_bottom < R { even(R as f32 - ((R * R - (R - from_bottom) * (R - from_bottom)) as f32).sqrt()) } else { 0 };
        let flare = if y - r.y < FLARE { (FLARE - (y - r.y)) / 2 * 2 } else { 0 };
        f(c, Rect::new(r.x + inset - flare, y, r.w - 2 * inset + 2 * flare, 1));
    }
}

/// Back, play or pause, on: in pixels.
fn media_sign(c: &mut Canvas, q: Rect, m: Extra, on: bool, ink: Color) {
    let (cx, cy) = (q.x + q.w / 2, q.y + q.h / 2);
    let tri = |c: &mut Canvas, x: i32, right: bool| {
        for k in 0..5 {
            let h = 2 * (5 - k);
            let xx = if right { x + k * 2 } else { x - k * 2 };
            c.fill(Rect::new(xx, cy - h / 2, 2, h), ink);
        }
    };
    match m {
        Extra::Play if on => {
            c.fill(Rect::new(cx - 5, cy - 5, 3, 10), ink);
            c.fill(Rect::new(cx + 2, cy - 5, 3, 10), ink);
        }
        Extra::Play => tri(c, cx - 4, true),
        Extra::Next => {
            tri(c, cx - 6, true);
            c.fill(Rect::new(cx + 5, cy - 5, 2, 10), ink);
        }
        _ => {
            tri(c, cx + 6, false);
            c.fill(Rect::new(cx - 7, cy - 5, 2, 10), ink);
        }
    }
}

/// Which of one's own programs uses a camera now (its name).
fn camera_user() -> Option<String> {
    let me = unsafe { getuid() };
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let name = e.file_name();
        let pid = name.to_string_lossy();
        if !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        // (only one's own: the others' are not to be read anyway)
        if std::os::unix::fs::MetadataExt::uid(&e.metadata().ok()?) != me {
            continue;
        }
        let Ok(fds) = std::fs::read_dir(e.path().join("fd")) else { continue };
        for f in fds.flatten() {
            if std::fs::read_link(f.path()).is_ok_and(|t| t.to_string_lossy().starts_with("/dev/video")) {
                return std::fs::read_to_string(e.path().join("comm")).ok().map(|s| s.trim().to_string());
            }
        }
    }
    None
}
extern "C" {
    fn getuid() -> u32;
}
/// Whether something records from a microphone now.
fn microphone_on() -> bool {
    let Ok(cards) = std::fs::read_dir("/proc/asound") else { return false };
    cards.flatten().filter(|c| c.file_name().to_string_lossy().starts_with("card")).any(|card| {
        std::fs::read_dir(card.path()).into_iter().flatten().flatten().filter(|p| p.file_name().to_string_lossy().ends_with('c')).any(|pcm| {
            std::fs::read_dir(pcm.path()).into_iter().flatten().flatten().any(|sub| std::fs::read_to_string(sub.path().join("status")).is_ok_and(|s| s.contains("RUNNING")))
        })
    })
}
