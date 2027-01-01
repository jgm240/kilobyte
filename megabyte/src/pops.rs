// (Part of desk.rs.) What is drawn, and what lies over the windows: the rail,
// the Programs panel, menus, the quick panel, the calendar, questions, notes.

use crate::natives::MONTHS;
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const TILE: (i32, i32) = (92, 78);
const ROW: i32 = 24;
const POWER: [(&str, Do); 4] = [("Lock", Do::Lock), ("Log out", Do::Logout), ("Restart", Do::Nothing), ("Shut down", Do::Nothing)];

/// Pointer shapes: '#' the outline, '+' the inside.
const ARROW: &str = "\
#
##
#+#
#++#
#+++#
#++++#
#+++++#
#++++++#
#+++++++#
#++++++++#
#+++++++++#
#++++++#####
#+++#++#
#++##++#
#+#  #++#
##   #++#
#     #++#
      #++#
       ##";
/// The usual pointer, for the login screen.
pub fn arrow(c: &mut Canvas, x: i32, y: i32, n: i32) {
    for (j, row) in ARROW.lines().enumerate() {
        for (i, ch) in row.bytes().enumerate().filter(|(_, b)| *b != b' ') {
            c.fill(Rect::new(x + i as i32 * n, y + j as i32 * n, n, n), if ch == b'#' { 0x0f0d1c } else { 0xffffff });
        }
    }
}
const WIDE: &str = "\
    #         #
   ##         ##
  #+#         #+#
 #++###########++#
#+++++++++++++++++#
 #++###########++#
  #+#         #+#
   ##         ##
    #         #";
const SLOPE: &str = "\
#########
#++++++#
#+++++#
#++++#
#+++++#
#++#+++#
#+# #+++#   #
##   #+++# ##
#     #+++#+#
       #++++#
      #+++++#
     #++++++#
    #########";

fn month_days(year: i32, month: i32) -> i32 {
    match month {
        1 => 28 + (year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)) as i32,
        3 | 5 | 8 | 10 => 30,
        _ => 31,
    }
}
/// Which day of the week (0 is Monday) a month begins with.
fn first_weekday(year: i32, month: i32) -> i32 {
    let (y, m) = if month < 2 { (year - 1, month + 13) } else { (year, month + 1) };
    let h = (1 + 13 * (m + 1) / 5 + y + y / 4 - y / 100 + y / 400) % 7; // (Zeller: 0 is Saturday)
    (h + 5) % 7
}

/// The thin line around panels and windows.
pub fn rim(l: &Look) -> Color {
    mix(l.panel, l.text, 74)
}

/// The first page of Programs.
fn tasks() -> &'static [App] {
    static ALL: std::sync::OnceLock<Vec<App>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| easy::TASKS.iter().map(|(id, name, help)| App { id: id.to_string(), cat: "start".into(), name: name.to_string(), help: help.to_string(), sign: String::new(), size: "M".into() }).collect())
}
/// What Help knows, as things to find.
fn answers() -> &'static [App] {
    static ALL: std::sync::OnceLock<Vec<App>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| easy::TOPICS.iter().enumerate().map(|(i, t)| App { id: format!("Help:{}", i), cat: "help".into(), name: t.title.into(), help: format!("Help: how do I… {}", t.title.to_lowercase()), sign: String::new(), size: "M".into() }).collect())
}
fn icon_of(a: &App) -> &str {
    match a.cat.as_str() {
        "help" => "Help",
        "recent" => icons::file_kind(&a.name, false),
        _ => &a.id,
    }
}
/// A sum typed into the search.
fn worked_out(q: &str) -> Option<String> {
    let sum = q.chars().any(|c| c.is_ascii_digit()) && q.trim_start_matches(['-', ' ']).contains(['+', '-', '*', '/', '^', '%']) && !q.chars().any(char::is_alphabetic);
    sum.then(|| crate::apps::calculate(q, 0.0, true)).flatten().map(crate::apps::number)
}

impl Desk {
    // --- the rail ----------------------------------------------------------------------
    /// The programs in the rail: the pinned ones, then the others that run.
    fn rail_apps(&self) -> Vec<String> {
        let mut v = self.pins.clone();
        for w in &self.windows {
            if !v.contains(&w.app) {
                v.push(w.app.clone());
            }
        }
        let most = (if self.upright() { self.size.1 - 168 - 54 } else { self.size.0 - 220 - 60 } / PIN).max(1) as usize;
        while v.len() > most {
            // No room: pinned programs that do not run go first.
            let i = v.iter().rposition(|a| !self.windows.iter().any(|w| w.app == *a)).unwrap_or(v.len() - 1);
            v.remove(i);
        }
        v
    }

    fn rail(&self) -> Vec<(Rect, Hit)> {
        let b = self.rail_box();
        let mut v = vec![];
        if self.upright() {
            let (x, h, t) = (if self.side == Side::Right { b.x + 2 } else { 0 }, b.bottom(), b.y);
            v.push((Rect::new(x, t, RAIL - 2, 48), Hit::Programs));
            for (i, a) in self.rail_apps().into_iter().enumerate() {
                v.push((Rect::new(x, t + 54 + i as i32 * PIN, RAIL - 2, PIN), Hit::App(a)));
            }
            for i in 0..if self.set_on("spaces") { SPACES as i32 } else { 0 } {
                v.push((Rect::new(x + 10 + i % 2 * 19, h - 164 + i / 2 * 19, 17, 17), Hit::Space(i as usize)));
            }
            v.push((Rect::new(x, h - 122, RAIL - 2, 32), Hit::Status));
            v.push((Rect::new(x, h - 88, RAIL - 2, 88), Hit::Clock));
        } else {
            // (at the top the dock may be higher than its buttons: they sit at its bottom, below the notch's edge)
            let (y, w) = (if self.side == Side::Bottom { b.y + 2 } else { b.bottom() - RAIL }, b.w);
            v.push((Rect::new(0, y, 54, RAIL - 2), Hit::Programs));
            // (the apps go round the notch, when it is in the dock)
            let notch = if self.side == Side::Top && self.band() == 0 { self.notch } else { Rect::default() };
            let mut x = 60;
            for a in self.rail_apps() {
                let mut r = Rect::new(x, y, PIN, RAIL - 2);
                if !notch.empty() && r.x < notch.right() && r.right() > notch.x {
                    r.x = notch.right() + 6;
                }
                x = r.right();
                v.push((r, Hit::App(a)));
            }
            for i in 0..if self.set_on("spaces") { SPACES as i32 } else { 0 } {
                v.push((Rect::new(w - 212 + i % 2 * 19, y + 9 + i / 2 * 19, 17, 17), Hit::Space(i as usize)));
            }
            v.push((Rect::new(w - 164, y, 56, RAIL - 2), Hit::Status));
            v.push((Rect::new(w - 104, y, 104, RAIL - 2), Hit::Clock));
        }
        v
    }

    fn rail_pressed(&mut self, b: u8) {
        let (x, y) = self.pointer;
        let Some((r, hit)) = self.rail().into_iter().find(|(r, _)| r.contains(x, y)) else { return };
        match hit {
            Hit::Programs => self.toggle_launcher(),
            Hit::Space(n) => self.go_space(n),
            Hit::Status => self.open_quick(),
            Hit::Clock => self.show_pop(Pop::Calendar(0)),
            Hit::App(a) => {
                let runs: Vec<(u32, String)> = self.windows.iter().filter(|w| w.app == a).map(|w| (w.id, w.title.clone())).collect();
                match (b, &runs[..]) {
                    (3, _) => {
                        let mut v: Vec<(String, Do)> = runs.iter().map(|(id, t)| (t.clone(), Do::Focus(*id))).collect();
                        if self.app(&a).is_some() {
                            v.push(("New window".into(), Do::Start(a.clone())));
                            v.push(if self.pins.contains(&a) { ("Take out of the dock".into(), Do::Unpin(a.clone())) } else { ("Keep in the dock".into(), Do::Pin(a.clone())) });
                        } else if self.pins.contains(&a) {
                            v.push(("Take out of the dock".into(), Do::Unpin(a.clone())));
                        }
                        if !runs.is_empty() {
                            v.push(("Close".into(), Do::CloseAll(a)));
                        }
                        self.menu_beside(v, r);
                    }
                    (2, _) | (_, []) => self.start(&a),
                    (_, [(id, _)]) => self.act(if self.focus == Some(*id) { Do::Minimise(*id) } else { Do::Focus(*id) }),
                    _ => self.menu_beside(runs.into_iter().map(|(id, t)| (t, Do::Focus(id))).collect(), r),
                }
            }
        }
    }

    // --- opening and closing them ---------------------------------------------------------
    fn show_pop(&mut self, p: Pop) {
        self.end_pop();
        match &p {
            Pop::Question(_) => tones::play("question"),
            Pop::Launcher(_) => tones::play("programs"),
            Pop::Switcher(..) => {}
            _ => tones::play("menu"),
        }
        // (those of the dock grow out of their button, like windows: motion.rs)
        let from = match &p {
            Pop::Launcher(_) => Some(Hit::Programs),
            Pop::Calendar(_) => Some(Hit::Clock),
            Pop::Quick => Some(Hit::Status),
            _ => None,
        };
        self.pop = Some(p);
        self.hover(self.pointer.0, self.pointer.1);
        self.hurt_pop();
        if matches!(self.pop, Some(Pop::Question(_))) {
            self.hurt_all();
        }
        if let (Some(h), Some(to)) = (from, self.pop_rect()) {
            let b = self.rail_place(&h);
            self.zoom(Rect::new(b.x + b.w / 2 - 8, b.y + b.h / 2 - 8, 16, 16), to);
        }
    }

    fn end_pop(&mut self) {
        self.hurt_pop();
        if matches!(self.pop, Some(Pop::Question(_))) {
            self.hurt_all();
        }
        self.pop = None;
    }

    fn hurt_pop(&mut self) {
        if let Some(r) = self.pop_rect() {
            self.hurt(Rect::new(r.x, r.y, r.w + SHADOW, r.h + SHADOW));
        }
    }

    fn pop_rect(&self) -> Option<Rect> {
        let (w, h) = self.size;
        Some(match self.pop.as_ref()? {
            Pop::Launcher(_) => self.beside(self.rail_place(&Hit::Programs), 640.min(self.work().w - 18), 520.min(self.work().h - 18)),
            Pop::Menu(m) => m.rect,
            Pop::Quick => self.quick_rect(),
            Pop::Calendar(_) => self.beside(self.rail_place(&Hit::Clock), 262, 252),
            Pop::Question(q) => {
                let n = wrap(&q.text, 340).len() as i32;
                Rect::new((w - 380) / 2, h / 3 - 50, 380, 96 + 17 * n)
            }
            Pop::Clips(sel) => self.clips_rect(*sel),
            Pop::Windows(_) => self.work().inset(2),
            Pop::Switcher(v, _) => {
                let n = (v.len() as i32).min((h - 60) / 40);
                Rect::new((w - 400) / 2, (h - n * 40 - 16) / 2, 400, n * 40 + 16)
            }
        })
    }


    fn rail_place(&self, what: &Hit) -> Rect {
        self.rail().into_iter().find(|(_, h)| h == what).map_or(Rect::default(), |(r, _)| r)
    }

    fn menu_beside(&mut self, items: Vec<(String, Do)>, at: Rect) {
        self.open_menu(items, 0, 0);
        if let Some(Pop::Menu(m)) = &self.pop {
            let r = self.beside(at, m.rect.w, m.rect.h);
            self.hurt_pop();
            if let Some(Pop::Menu(m)) = &mut self.pop {
                m.rect = r;
            }
            self.hurt_pop();
        }
    }

    fn open_menu(&mut self, items: Vec<(String, Do)>, x: i32, y: i32) {
        if items.is_empty() {
            return;
        }
        let w = items.iter().map(|(t, _)| text_width(t)).max().unwrap_or(0).clamp(120, 320) + 28;
        let h = items.len() as i32 * ROW + 10;
        let rect = Rect::new(x.min(self.size.0 - w - SHADOW).max(0), y.min(self.size.1 - h - SHADOW).max(0), w, h);
        self.show_pop(Pop::Menu(Menu { items, rect, sel: None }));
    }

    fn window_menu(&mut self, id: u32) {
        let space = self.space;
        let Some(w) = self.win(id) else { return };
        let mut v = vec![("Minimise".to_string(), Do::Minimise(id)), (if w.restore.is_some() { "Old size" } else { "Maximise" }.to_string(), Do::Maximise(id))];
        for n in (0..SPACES).filter(|n| *n != space) {
            v.push((format!("To workspace {}", n + 1), Do::ToSpace(id, n)));
        }
        v.push(("-".into(), Do::Nothing));
        v.push(("Close".into(), Do::Close(id)));
        self.open_menu(v, self.pointer.0, self.pointer.1);
    }

    fn ask(&mut self, title: &str, text: &str, yes: &str, act: Do) {
        self.show_pop(Pop::Question(Question { title: title.into(), text: text.into(), yes: yes.into(), act, sel: true }));
    }

    fn ask_power(&mut self, what: &'static str) {
        let n = self.windows.len();
        let open = match n {
            0 => String::new(),
            1 => " One window is still open; save your work first.".into(),
            n => format!(" {} windows are still open; save your work first.", n),
        };
        if what == "reboot" {
            self.ask("Restart", &format!("Restart the computer?{}", open), "Restart", Do::Power("reboot"));
        } else {
            self.ask("Shut down", &format!("Turn the computer off?{}", open), "Shut down", Do::Power("poweroff"));
        }
    }

    fn power_button(&mut self, i: usize) {
        match i {
            0 => {
                self.end_pop();
                self.lock(None);
            }
            1 if self.windows.is_empty() => self.wants.push(Want::Logout),
            1 => self.ask("Log out", "Log out and close all windows? Save your work first.", "Log out", Do::Logout),
            2 => self.ask_power("reboot"),
            _ => self.ask_power("poweroff"),
        }
    }

    /// One's picture, below the categories of Programs.
    fn me_box(&self) -> Rect {
        let r = self.pop_rect().unwrap_or_default();
        Rect::new(r.x + 45, r.y + 46 + self.shown_cats().len() as i32 * 30 + 6, 52, 52)
    }
    fn first_page(&self) -> usize {
        if self.settings.get("first", "start") == "all" || !self.set_on("start_here") { 1 } else { 0 }
    }
    /// The groups in the Programs menu, in their order (Start here can be switched off).
    fn shown_cats(&self) -> Vec<usize> {
        (0..CATEGORIES.len()).filter(|i| CATEGORIES[*i].0 != "start" || self.set_on("start_here")).collect()
    }
    fn toggle_launcher(&mut self) {
        if matches!(self.pop, Some(Pop::Launcher(_))) {
            return self.end_pop();
        }
        self.show_pop(Pop::Launcher(Launcher { cat: self.first_page(), query: String::new(), sel: 0, top: 0 }));
        if self.apps_read.is_none_or(|t| t.elapsed() > Duration::from_secs(20)) {
            self.read_apps();
        }
    }

    // --- the Programs panel -------------------------------------------------------------------
    /// Some programs are in two categories: is this the first time it is listed?
    fn first(&self, i: usize) -> bool {
        !self.apps[..i].iter().any(|a| a.name == self.apps[i].name)
    }

    /// The programs to show for what is typed or the chosen category.
    fn found(&self, l: &Launcher) -> Vec<&App> {
        let q = l.query.trim().to_lowercase();
        if q.is_empty() {
            let cat = CATEGORIES[l.cat].0;
            if cat == "start" {
                return tasks().iter().filter(|t| self.app(&t.id).is_some()).collect();
            }
            if cat == "recent" && !self.set_on("recent") {
                return vec![];
            }
            if cat == "recent" {
                return self.extra.iter().filter(|a| a.cat == cat).collect();
            }
            return self.apps.iter().enumerate().filter(|(i, a)| (cat.is_empty() && self.first(*i)) || a.cat == cat || (cat == "more" && !CATEGORIES.iter().any(|c| c.0 == a.cat))).map(|(_, a)| a).collect();
        }
        let mut v: Vec<(i32, &App)> = self
            .apps
            .iter()
            .enumerate()
            .filter(|(i, _)| self.first(*i))
            .filter_map(|(_, a)| {
                // (by its name in English and, when the desktop speaks German, in German)
                let names = [a.name.to_lowercase(), crate::words::tr(&a.name).to_lowercase()];
                let help = format!("{} {}", a.help, crate::words::tr(&a.help)).to_lowercase();
                let rank = if names.iter().any(|n| n.starts_with(&q)) {
                    0
                } else if names.iter().any(|n| n.split([' ', '-', '(']).any(|w| w.starts_with(&q))) {
                    1
                } else if names.iter().any(|n| n.contains(&q)) {
                    2
                } else if help.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) || a.id.to_lowercase().starts_with(&q) || easy::words(&a.id).split(' ').any(|w| w.starts_with(&q)) {
                    3
                } else {
                    return None;
                };
                Some((rank, a))
            })
            .collect();
        // settings, files and what Help knows come after the programs
        let has = |t: &str, k: i32| q.replace('-', "").split_whitespace().all(|w| t.to_lowercase().replace('-', "").split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w))).then_some(k);
        v.extend(self.extra.iter().filter_map(|a| {
            let name = format!("{} {}", a.name, crate::words::tr(&a.name));
            let rank = has(&name, 2).or_else(|| if a.cat == "setting" { has(&format!("{} {} {}", name, a.help, crate::words::tr(&a.help)), 4) } else { None })?;
            Some((rank, a))
        }));
        if q.len() > 1 {
            v.extend(easy::topics(&q).into_iter().filter(|_| q.chars().any(|c| c.is_alphanumeric())).take(4).map(|i| (5, &answers()[i])));
        }
        v.sort_by_key(|(r, _)| *r);
        v.into_iter().map(|(_, a)| a).collect()
    }

    /// Where the programs are drawn, and how many columns and rows there are.
    fn tile(&self) -> (i32, i32) {
        match &self.pop {
            Some(Pop::Launcher(l)) if l.query.trim().is_empty() && CATEGORIES[l.cat].0 == "start" => (240, 54),
            _ => TILE,
        }
    }
    fn launcher_grid(&self) -> (Rect, usize, usize) {
        let tile = self.tile();
        let r = self.pop_rect().unwrap_or_default();
        let g = Rect::new(r.x + 140, r.y + 46, r.w - 152, r.h - 46 - 66);
        (g, (g.w / tile.0).max(1) as usize, (g.h / tile.1).max(1) as usize)
    }

    fn launcher_scroll(&mut self, n: i32) {
        let (_, cols, rows) = self.launcher_grid();
        let Some(Pop::Launcher(l)) = &self.pop else { return };
        let all = self.found(l).len().div_ceil(cols);
        if let Some(Pop::Launcher(l)) = &mut self.pop {
            l.top = (l.top as i32 + n).clamp(0, all.saturating_sub(rows) as i32) as usize;
        }
        self.hurt_pop();
        self.pop_moved(self.pointer.0, self.pointer.1);
    }

    fn launcher_sel(&mut self, to: i32) {
        let (_, cols, rows) = self.launcher_grid();
        let Some(Pop::Launcher(l)) = &self.pop else { return };
        let n = self.found(l).len();
        if let Some(Pop::Launcher(l)) = &mut self.pop {
            l.sel = to.clamp(0, n.max(1) as i32 - 1) as usize;
            l.top = l.top.min(l.sel / cols).max((l.sel / cols + 1).saturating_sub(rows));
        }
        self.hurt_pop();
    }

    fn launcher_start(&mut self) {
        let Some(Pop::Launcher(l)) = &self.pop else { return };
        if let Some(sum) = worked_out(&l.query) {
            self.end_pop();
            self.set_clip(sum.clone());
            return self.note("Worked out", &format!("{} (copied: Ctrl+V puts it where you type)", sum), 6);
        }
        if let Some(id) = self.found(l).get(l.sel).map(|a| a.id.clone()) {
            self.end_pop();
            self.start(&id);
        }
    }

    // --- the mouse and keys in them ----------------------------------------------------------------
    fn power_rects(r: Rect) -> [Rect; 4] {
        let w = (r.w - 24 - 18) / 4;
        std::array::from_fn(|i| Rect::new(r.x + 12 + i as i32 * (w + 6), r.bottom() - 36, w, 26))
    }


    fn pop_moved(&mut self, x: i32, y: i32) {
        if let Some(Pop::Windows(_)) = &self.pop {
            return self.windows_over(x, y);
        }
        if let (Some(Pop::Clips(sel)), Some(r)) = (&self.pop, self.pop_rect()) {
            let sel = *sel;
            if let Some(i) = self.clip_at(r, sel, x, y).filter(|i| *i != sel && *i < self.clips.len()) {
                // (the list stays where it is under the pointer)
                if self.clip_rows(i).1 == self.clip_rows(sel).1 {
                    self.pop = Some(Pop::Clips(i));
                    self.hurt_pop();
                }
            }
            return;
        }
        let (grid, tile) = (self.launcher_grid(), self.tile());
        let n = if let Some(Pop::Launcher(l)) = &self.pop { self.found(l).len() } else { 0 };
        let again = match &mut self.pop {
            Some(Pop::Launcher(l)) => {
                let (g, cols, rows) = grid;
                let (c, r) = ((x - g.x).div_euclid(tile.0), (y - g.y).div_euclid(tile.1));
                let i = (l.top + r.max(0) as usize) * cols + c.max(0) as usize;
                let on = c >= 0 && r >= 0 && c < cols as i32 && r < rows as i32 && i < n && i != l.sel;
                if on {
                    l.sel = i;
                }
                on
            }
            Some(Pop::Menu(m)) => {
                let i = if m.rect.contains(x, y) { ((y - m.rect.y - 5).div_euclid(ROW)).try_into().ok().filter(|i: &usize| *i < m.items.len() && m.items[*i].0 != "-") } else { m.sel };
                std::mem::replace(&mut m.sel, i) != i
            }
            _ => false,
        };
        if again {
            self.hurt_pop();
        }
    }

    /// A click while something is open; true when the click is used up.
    fn pop_pressed(&mut self, x: i32, y: i32, b: u8) -> bool {
        let Some(r) = self.pop_rect() else { return false };
        if !r.contains(x, y) {
            if matches!(self.pop, Some(Pop::Question(_))) {
                return true;
            }
            let hit = self.rail().into_iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h);
            // A second click on what opened it only closes it.
            let same = matches!((&self.pop, hit), (Some(Pop::Launcher(_)), Some(Hit::Programs)) | (Some(Pop::Quick), Some(Hit::Status)) | (Some(Pop::Calendar(_)), Some(Hit::Clock)));
            self.end_pop();
            return same;
        }
        if matches!(self.pop, Some(Pop::Launcher(_))) && r.bottom() - 64 - self.me_box().y > 92 && self.me_box().contains(x, y) {
            self.end_pop();
            self.start("Settings:Face");
            return true;
        }
        if let Some(Pop::Windows(_)) = &self.pop {
            self.windows_pressed(x, y);
            return true;
        }
        if let Some(Pop::Clips(sel)) = &self.pop {
            let sel = *sel;
            self.clips_pressed(r, sel, x, y);
            return true;
        }
        let (grid, tile) = (self.launcher_grid(), self.tile());
        match &mut self.pop {
            Some(Pop::Launcher(l)) => {
                if let Some(i) = Desk::power_rects(r).iter().position(|q| q.contains(x, y)) {
                    self.power_button(i);
                    return true;
                }
                let (g, cols, rows) = grid;
                if x < g.x {
                    let i = (y - r.y - 46).div_euclid(30);
                    let cats = self.shown_cats();
                    if let Some(&cat) = usize::try_from(i).ok().and_then(|i| cats.get(i)) {
                        let Some(Pop::Launcher(l)) = &mut self.pop else { return true };
                        *l = Launcher { cat, query: String::new(), sel: 0, top: 0 };
                        self.hurt_pop();
                    }
                } else if g.contains(x, y) {
                    let (c, q) = ((x - g.x) / tile.0, (y - g.y) / tile.1);
                    let i = (l.top + q as usize) * cols + c as usize;
                    if c < cols as i32 && q < rows as i32 {
                        if let Some(Pop::Launcher(l)) = &self.pop {
                            if let Some(id) = self.found(l).get(i).map(|a| a.id.clone()) {
                                if b == 3 && !id.starts_with("file:") {
                                    let pin = if self.pins.contains(&id) { ("Take out of the dock".into(), Do::Unpin(id.clone())) } else { ("Keep in the dock".into(), Do::Pin(id.clone())) };
                                    self.open_menu(vec![("Open".into(), Do::Start(id.clone())), pin, ("Put on the desktop".into(), Do::Shortcut(id))], x, y);
                                } else {
                                    self.end_pop();
                                    self.start(&id);
                                }
                            }
                        }
                    }
                }
            }
            Some(Pop::Menu(m)) => {
                let i = (y - m.rect.y - 5).div_euclid(ROW);
                if i >= 0 && (i as usize) < m.items.len() {
                    let act = m.items[i as usize].1.clone();
                    self.end_pop();
                    self.act(act);
                }
            }
            Some(Pop::Quick) => self.quick_pressed(x, y),
            Some(Pop::Calendar(m)) => {
                if y < r.y + 36 {
                    *m = if x < r.x + 40 { *m - 1 } else if x > r.right() - 40 { *m + 1 } else { 0 };
                    self.hurt_pop();
                }
            }
            Some(Pop::Question(q)) => {
                let (yes, no) = Desk::answers(r);
                if yes.contains(x, y) {
                    let act = q.act.clone();
                    self.end_pop();
                    self.act(act);
                } else if no.contains(x, y) {
                    self.end_pop();
                }
            }
            Some(Pop::Switcher(v, i)) => {
                *i = (((y - r.y - 8) / 40).max(0) as usize).min(v.len() - 1);
                self.finish_switch();
            }
            Some(Pop::Clips(_) | Pop::Windows(_)) | None => {}
        }
        true
    }

    fn answers(r: Rect) -> (Rect, Rect) {
        (Rect::new(r.right() - 232, r.bottom() - 38, 106, 28), Rect::new(r.right() - 118, r.bottom() - 38, 106, 28))
    }

    fn pop_key(&mut self, k: &Key) {
        // (a password being typed, or a page of its own: Esc goes back there first)
        if matches!(self.pop, Some(Pop::Quick)) && (self.quick.pass.is_some() || self.quick.page != QPage::Main) && self.quick_key(k) {
            return;
        }
        if k.sym == Sym::Esc {
            if let Some(Pop::Launcher(l)) = &mut self.pop {
                if !l.query.is_empty() {
                    l.query.clear();
                    return self.launcher_sel(0);
                }
            }
            return self.end_pop();
        }
        let cols = self.launcher_grid().1 as i32;
        match &mut self.pop {
            Some(Pop::Launcher(l)) => {
                let i = l.sel as i32;
                match k.sym {
                    Sym::Char(c) if k.mods & (CTRL | ALT) == 0 => {
                        if l.query.chars().count() < 40 {
                            l.query.push(c);
                        }
                        (l.sel, l.top) = (0, 0);
                    }
                    Sym::Backspace => {
                        l.query.pop();
                        (l.sel, l.top) = (0, 0);
                    }
                    Sym::Tab => {
                        let cats = self.shown_cats();
                        let n = cats.len();
                        let Some(Pop::Launcher(l)) = &mut self.pop else { return };
                        let at = cats.iter().position(|c| *c == l.cat).unwrap_or(0);
                        let cat = cats[(at + if k.mods & SHIFT != 0 { n - 1 } else { 1 }) % n];
                        *l = Launcher { cat, query: String::new(), sel: 0, top: 0 };
                    }
                    Sym::Enter => return self.launcher_start(),
                    Sym::Left => return self.launcher_sel(i - 1),
                    Sym::Right => return self.launcher_sel(i + 1),
                    Sym::Up => return self.launcher_sel(if i >= cols { i - cols } else { i }),
                    Sym::Down => return self.launcher_sel(i + cols),
                    Sym::PageUp => return self.launcher_sel(i - 3 * cols),
                    Sym::PageDown => return self.launcher_sel(i + 3 * cols),
                    _ => {}
                }
                self.hurt_pop();
            }
            Some(Pop::Menu(m)) => {
                let n = m.items.len();
                match k.sym {
                    Sym::Down | Sym::Tab | Sym::Up => {
                        // (a line between them is passed over)
                        let up = k.sym == Sym::Up;
                        let mut i = m.sel.map_or(if up { n - 1 } else { 0 }, |i| if up { (i + n - 1) % n } else { (i + 1) % n });
                        if m.items[i].0 == "-" {
                            i = if up { (i + n - 1) % n } else { (i + 1) % n };
                        }
                        m.sel = Some(i);
                    }
                    Sym::Enter => {
                        if let Some(act) = m.sel.map(|i| m.items[i].1.clone()) {
                            self.end_pop();
                            self.act(act);
                        }
                    }
                    _ => {}
                }
                self.hurt_pop();
            }
            Some(Pop::Question(q)) => {
                match k.sym {
                    Sym::Left | Sym::Right | Sym::Tab => q.sel = !q.sel,
                    Sym::Enter => {
                        let act = if q.sel { q.act.clone() } else { Do::Nothing };
                        self.end_pop();
                        self.act(act);
                    }
                    _ => {}
                }
                self.hurt_pop();
            }
            Some(Pop::Clips(_)) => self.clips_key(k),
            Some(Pop::Windows(_)) => self.windows_key(k),
            Some(Pop::Calendar(m)) => {
                match k.sym {
                    Sym::Left | Sym::PageUp => *m -= 1,
                    Sym::Right | Sym::PageDown => *m += 1,
                    Sym::Home => *m = 0,
                    _ => {}
                }
                self.hurt_pop();
            }
            Some(Pop::Quick) => {
                self.quick_key(k);
            }
            _ => {}
        }
    }

    // --- the desktop itself -----------------------------------------------------------------------
    fn icon_rect(&self, i: usize) -> Rect {
        let a = self.work();
        let rows = ((a.h - 20) / 84).max(1);
        let i = i as i32;
        Rect::new(a.x + 12 + i / rows * 96, a.y + 12 + i % rows * 84, 88, 76)
    }

    // --- the pets -----------------------------------------------------------------------------------
    /// What they can climb on.
    fn world(&self) -> World {
        let a = self.work();
        let windows: Vec<(u32, Rect)> = self.windows.iter().filter(|w| self.visible(w)).map(|w| (w.id, w.rect)).collect();
        // the free place in the dock: after the programs, before the small desktops
        let (b, up) = (self.rail_box(), self.upright());
        let (mut from, mut to) = (0, if up { b.h } else { b.w });
        for (r, hit) in self.rail() {
            let (lo, hi) = if up { (r.y, r.bottom()) } else { (r.x, r.right()) };
            if matches!(hit, Hit::Programs | Hit::App(_)) { from = from.max(hi) } else { to = to.min(lo) }
        }
        let free = if up { Rect::new(b.x + 1, from + 2, RAIL - 2, to - from - 8) } else { Rect::new(from + 6, b.y + 2, to - from - 12, RAIL - 5) };
        let covered = windows.iter().any(|w| w.1.and(a) == a);
        World { a, windows, dock: (free.w > 0 && free.h > 0).then_some(free), covered }
    }
    /// How far in front one is: 0 on the desktop, 1 on the lowest window.
    fn layer(&self, p: &Pet) -> usize {
        let of = |on: On| match on {
            On::Ground => 0,
            On::Window(id) => self.index(id).map_or(0, |i| i + 1),
            On::Dock => usize::MAX,
        };
        p.stands().into_iter().map(of).max().unwrap_or(0)
    }
    fn pet_at(&self, x: i32, y: i32) -> Option<usize> {
        self.pets.iter().rposition(|p| {
            if p.gone {
                return false;
            }
            let z = self.layer(p);
            p.place().contains(x, y) && (z == usize::MAX || !self.rail_box().contains(x, y) && !self.windows.iter().skip(z).any(|w| self.visible(w) && w.part(x, y).is_some()))
        })
    }
    fn pet_pressed(&mut self, i: usize, b: u8) {
        if b == 3 {
            let mut v: Vec<(String, Do)> = self.pets[i].menu().into_iter().map(|(t, w)| (t, Do::Pet(i, w))).collect();
            v.push(("Change your pet…".into(), Do::Start("Settings:Pet".into())));
            if self.pets[i].guest.is_some() {
                // (somebody else's: nothing to change about it)
                v.truncate(v.len() - 1);
                v.push(("Go home now".into(), Do::Pet(i, "home")));
                if let Some(f) = self.pets[i].guest.as_ref().and_then(|g| g.file.clone()) {
                    v.push(("Take what it brought".into(), Do::Take(f)));
                }
                return self.open_menu(v, self.pointer.0, self.pointer.1);
            }
            v.push(("Visit somebody…".into(), Do::Start("mb:visit".into())));
            v.push(("Send home".into(), Do::Set("cat", "0")));
            return self.open_menu(v, self.pointer.0, self.pointer.1);
        }
        self.hurt(self.pets[i].room());
        self.pets[i].act("stroke");
        self.hurt(self.pets[i].room());
    }

    fn desktop_pressed(&mut self, b: u8, twice: bool) {
        let (x, y) = self.pointer;
        let i = (0..self.icons.len()).find(|i| self.icon_rect(*i).contains(x, y));
        for k in [self.icon_sel, i].into_iter().flatten() {
            self.hurt(self.icon_rect(k));
        }
        self.icon_sel = i;
        let start = |t: &str, id: &str| (t.to_string(), Do::Start(id.to_string()));
        let Some(k) = i.map(|i| &self.icons[i]) else {
            if b == 3 {
                let line = || ("-".to_string(), Do::Nothing);
                self.open_menu(vec![start("New sticky note", "mb:sticky"), ("New folder".into(), Do::NewFolder), ("Shortcut to a program…".into(), Do::ToDesktop), line(), start("Change the wallpaper…", "Settings:Wallpaper"), start("Settings", "mb:settings"), line(), start("Terminal", "mb:terminal"), start("Help", "mb:help")], x, y);
            }
            return;
        };
        let p = k.path.clone();
        let twice = twice || self.set_on("one_click");
        match (b, k.kind) {
            (1, "") if twice && self.set_on("one_click") => {
                // (it opens when the button goes up, or else it could not be dragged)
                self.drag = i.map(|i| Drag::Icon { i, from: (x, y), started: false });
            }
            (1, "drive") if twice => self.start(&format!("Drive:open:{}", p.display())),
            (3, "drive") => {
                let mut v = vec![("Open".to_string(), Do::Start(format!("Drive:open:{}", p.display()))), ("Take out".to_string(), Do::Start(format!("Drive:eject:{}", p.display())))];
                v.push(if k.app == "Disc" { start("Disc Player", "Disc") } else { start("Format or back up…", "USB") });
                self.open_menu(v, x, y);
            }
            (1, "home") if twice => self.start("mb:files"),
            (1, "trash") if twice => self.start("mb:trash"),
            (1, "help") if twice => self.start("mb:help"),
            (1, "") if twice => self.open(&p, false),
            (1, "") => self.drag = i.map(|i| Drag::Icon { i, from: (x, y), started: false }),
            (3, "trash") => {
                let mut v = vec![start("Open", "mb:trash")];
                if self.trash_full {
                    v.push(("Empty the trash…".into(), Do::AskEmpty));
                }
                self.open_menu(v, x, y);
            }
            (3, "home" | "help") => {
                let id = if k.kind == "home" { "mb:files" } else { "mb:help" };
                self.open_menu(vec![start("Open", id), ("Hide these three".into(), Do::Set("desk_icons", "0"))], x, y);
            }
            (3, _) if !k.app.is_empty() => {
                let id = k.app.clone();
                self.open_menu(vec![("Open".into(), Do::Start(id.clone())), ("Keep in the dock".into(), Do::Pin(id)), ("Take off the desktop".into(), Do::Trash(vec![p]))], x, y);
            }
            (3, _) => {
                let mut v = vec![("Open".into(), Do::Open(p.clone(), false)), ("Open with…".into(), Do::Open(p.clone(), true))];
                if icons::file_kind(&self.icons[i.unwrap_or(0)].name, false) == "image" {
                    v.push(("Look at it".into(), Do::With("mb:view", p.clone())));
                }
                v.push(("Throw away".into(), Do::Trash(vec![p])));
                self.open_menu(v, x, y);
            }
            _ => {}
        }
    }

    /// A file on the desktop was let go: over the trash, a folder or nothing.
    fn drop_icon(&mut self, i: usize) {
        self.hurt_all();
        let (x, y) = self.pointer;
        let Some(from) = self.icons.get(i).map(|k| k.path.clone()) else { return };
        if self.extend_drop(&from) {
            return;
        }
        let to = (0..self.icons.len()).find(|n| *n != i && self.icon_rect(*n).contains(x, y)).map(|n| &self.icons[n]);
        match to.map(|k| (k.kind, k.dir, k.path.clone())) {
            Some(("trash", ..)) => self.throw_away(vec![from]),
            Some((_, true, dir)) => {
                let new = dir.join(from.file_name().unwrap_or_default());
                if new.exists() || std::fs::rename(&from, &new).is_err() {
                    self.note("Not moved", "There is one with that name already, or it may not go there.", 8);
                }
                self.slow_next = Instant::now();
            }
            _ => {}
        }
    }

    // --- drawing --------------------------------------------------------------------------------------
    /// Bring `canvas` up to date; gives the places that changed.
    pub fn compose(&mut self) -> Vec<Rect> {
        let todo = std::mem::take(&mut self.damage);
        let mut c = std::mem::replace(&mut self.canvas, Canvas::new(1, 1));
        let todo = if self.glass.on { self.compose_glass(&mut c, todo) } else { todo };
        if !self.glass.on {
            for r in &todo {
                c.set_clip(*r);
                self.draw(&mut c);
            }
        }
        c.set_clip(c.all());
        self.canvas = c;
        todo
    }
    /// The same with glass. What changes is seen through every pane near it, so
    /// those places change as well; and to draw a pane, what is around the place
    /// has to be there. So more is drawn, aside, and only the place is taken.
    fn compose_glass(&mut self, c: &mut Canvas, todo: Vec<Rect>) -> Vec<Rect> {
        let panes = self.panes();
        let far = self.glass.reach();
        let near = |r: Rect| panes.iter().filter(|p| p.hits(r)).count() as i32;
        for r in todo {
            let wide = r.inset(-far);
            self.hurt(if near(wide) > 0 { wide } else { r });
        }
        let todo = std::mem::take(&mut self.damage);
        let mut aside = std::mem::replace(&mut self.aside, Canvas::new(1, 1));
        if (aside.w, aside.h) != (c.w, c.h) {
            aside = Canvas::new(c.w, c.h);
        }
        for r in &todo {
            let n = near(r.inset(-far)).min(5);
            if n == 0 {
                c.set_clip(*r);
                self.draw(c);
                continue;
            }
            aside.set_clip(r.inset(-far * n));
            self.draw(&mut aside);
            c.set_clip(*r);
            c.blit(&aside.px, aside.w, aside.h, 0, 0);
        }
        self.aside = aside;
        todo
    }
    /// Everything that is glass just now.
    fn panes(&self) -> Vec<Rect> {
        if self.saver.is_some() || self.lock.is_some() || self.frozen.is_some() {
            return vec![];
        }
        let mut v: Vec<Rect> = self.windows.iter().filter(|w| self.visible(w)).map(|w| w.ground(&self.look, &self.theme, false, self.glass.windows).0).filter(|r| !r.empty()).collect();
        v.push(self.rail_box());
        v.extend(self.pop_rect());
        v.extend(self.tip_rect());
        v.extend(self.note_rects());
        v.extend(self.tile_rects().into_iter().map(|t| t.0));
        v
    }
    fn lift(&self, c: &Canvas, r: Rect) -> Option<Pane> {
        self.glass.lift(c, r, corner(r), r)
    }
    fn lay(&self, c: &mut Canvas, p: Option<Pane>, l: &Look) {
        self.glass.lay(c, p, &[l.panel, l.well], rim(l), [l.text, l.dim]);
    }

    fn draw(&mut self, c: &mut Canvas) {
        let l = self.look;
        if let Some(mut s) = self.saver.take() {
            s.draw(c, self.all());
            self.saver = Some(s);
            return;
        }
        if let Some(k) = &self.lock {
            return k.draw(c, &self.wall, &l, &self.status);
        }
        if self.frozen.is_some() {
            return self.draw_frozen(c, &l);
        }
        // What lies wholly under a window is not drawn.
        let space = self.space;
        let clip = c.clip();
        let (glass, theme) = (self.glass, self.theme);
        let bottom = self.windows.iter().rposition(|w| {
            // (glass hides nothing)
            let solid = if !glass.on { w.rect } else if w.ground(&l, &theme, false, glass.windows).0 == w.rect { Rect::default() } else { w.inside() };
            !w.minimised && w.space == space && solid.inset(crate::gfx::radius().max(2)).and(clip) == clip
        });
        if bottom.is_none() {
            c.blit(&self.wall.px, self.wall.w, self.wall.h, 0, 0);
            if let Some(f) = self.valley.as_ref().and_then(|v| v.falling.as_ref()) {
                f.draw(c);
            }
            // the open hard drive: what moves, in the screen's own pixels
            if let Some((d, ..)) = &self.hdd {
                let n = self.scale.max(1);
                let a = d.area;
                let r = Rect::new(a.x / n, a.y / n, a.w / n, a.h / n);
                if r.hits(clip) {
                    if n > 1 {
                        crate::xapp::sharp(c, &d.frame, (a.w, a.h), r, n);
                    } else {
                        c.blit(&d.frame, a.w, a.h, a.x, a.y);
                    }
                }
            }
            self.draw_desktop(c, &l);
        }
        let hover = self.hover_part;
        let snow: HashMap<u32, i32> = self.windows.iter().map(|w| (w.id, self.snow_on(w.id))).collect();
        let layers: Vec<usize> = self.pets.iter().map(|p| self.layer(p)).collect();
        for (i, w) in self.windows.iter_mut().enumerate().skip(bottom.unwrap_or(0)).filter(|(_, w)| !w.minimised && w.space == space) {
            let on = Some(w.id) == self.focus;
            let (part, ground) = if glass.on { w.ground(&l, &theme, on, glass.windows) } else { (Rect::default(), vec![]) };
            let under = glass.lift(c, w.rect, w.corner(), part);
            w.draw(c, &l, &theme, on, hover.filter(|(id, _)| *id == w.id).map(|(_, p)| p));
            glass.lay(c, under, &ground, rim(&l), if on { [l.text, l.dim] } else { [l.dim; 2] });
            living::cover(c, w.rect, snow[&w.id], w.id as i32);
            if let Some(i) = &self.inside {
                Desk::draw_inside(i, w, c);
            }
            self.pets.iter().zip(&layers).filter(|(_, z)| **z == i + 1).for_each(|(p, _)| p.draw(c, &l));
        }
        if let Some(r) = self.snap {
            let r = r.inset(8);
            c.dither(r, l.accent, 5);
            c.frame(r, 3, l.accent);
        }
        if self.rail_box().hits(clip) {
            self.draw_rail(c, &l);
        }
        self.pets.iter().zip(&layers).filter(|(_, z)| **z == usize::MAX).for_each(|(p, _)| p.draw(c, &l));
        self.draw_inside_all(c, &l);
        if let Some(r) = self.pop_rect() {
            // (a question waits for its answer: the rest steps back)
            if matches!(self.pop, Some(Pop::Question(_))) {
                c.shade(clip, 0x0a0812, 110);
            }
            if Rect::new(r.x, r.y, r.w + SHADOW, r.h + SHADOW).hits(clip) {
                let glass = self.lift(c, r);
                c.shadow(r, corner(r), SHADOW, l.line);
                let under = c.corners(r, corner(r));
                self.raised(c, r, &l);
                self.draw_pop(c, r, &l);
                c.cut(&under, rim(&l));
                self.lay(c, glass, &l);
            }
        } else {
            self.draw_tip(c, &l);
        }
        for (n, r) in self.notes.iter().zip(self.note_rects()) {
            let glass = self.lift(c, r);
            c.shadow(r, corner(r), SHADOW, l.line);
            let under = c.corners(r, corner(r));
            self.raised(c, r, &l);
            c.fill(Rect::new(r.x + 2, r.y + 2, 5, r.h - 4), l.accent);
            c.cut(&under, rim(&l));
            crate::words::raw(|| c.text(r.x + 17, r.y + 8, &n.title, l.accent));
            for (i, t) in n.lines.iter().enumerate() {
                c.text(r.x + 17, r.y + 28 + 17 * i as i32, t, l.text);
            }
            if let Some((t, _)) = &n.act {
                button(c, Rect::new(r.x + 17, r.bottom() - 37, text_width(t) + 28, 27), t, &l, true);
            }
            self.lay(c, glass, &l);
        }
        if let Some(Drag::Icon { i, started: true, .. }) = self.drag {
            if let Some(k) = self.icons.get(i) {
                icons::draw(c, self.pointer.0 - 16, self.pointer.1 - 16, 2, icons::file_kind(&k.name, k.dir), "", "");
            }
        }
        // the notch hidden: a black band over all of it, as if the screen began below
        let b = self.band();
        if b > 0 {
            c.fill(Rect::new(0, 0, self.size.0, b), 0x000000);
        }
        // Extend Notch, over everything (extend.rs)
        let l = self.look;
        self.draw_extend(c, &l);
    }

    /// A panel with its outline and light edge.
    fn raised(&self, c: &mut Canvas, r: Rect, l: &Look) {
        c.chip_line(r, rim(l), l.panel);
    }

    fn draw_desktop(&self, c: &mut Canvas, l: &Look) {
        for (i, k) in self.icons.iter().enumerate() {
            let r = self.icon_rect(i);
            if !r.hits(c.clip()) || r.right() > self.work().right() {
                continue;
            }
            let on = self.icon_sel == Some(i);
            if on {
                c.chip(r, l.accent);
            }
            let art = match k.kind { "home" => "Files", "trash" => "Trash", "help" => "Help", _ => icons::file_kind(&k.name, k.dir) };
            let a = self.app(&k.app).or_else(|| self.extra.iter().find(|a| a.id == k.app));
            let (art, sign, cat) = if k.kind == "drive" { (k.app.as_str(), "", "") } else if k.app.is_empty() { (art, "", "") } else { (k.app.as_str(), a.map_or("?", |a| &a.sign), a.map_or("more", |a| &a.cat)) };
            if k.kind == "trash" && self.trash_full {
                icons::draw(c, r.x + r.w / 2 - 10, r.y - 3, 1, "file", "", "");
            }
            icons::draw(c, r.x + (r.w - 32) / 2, r.y + 3, 2, art, sign, cat);
            if k.link {
                // a small arrow: it lies somewhere else
                let q = Rect::new(r.x + (r.w - 32) / 2 - 3, r.y + 22, 14, 14);
                c.fill(q, l.line);
                c.fill(q.inset(1), 0xffffff);
                for i in 0..5 {
                    c.fill(Rect::new(q.x + 3 + i, q.y + 9 - i, 2, 2), 0x20242c);
                }
                c.fill(Rect::new(q.x + 5, q.y + 4, 6, 2), 0x20242c);
                c.fill(Rect::new(q.x + 9, q.y + 4, 2, 6), 0x20242c);
            }
            for (n, t) in name_lines(&k.name, r.w - 6).iter().enumerate() {
                let w = text_width(t);
                let (x, y) = (r.x + (r.w - w) / 2, r.y + 38 + 17 * n as i32);
                if !on {
                    // (see-through, with rounded corners of pixels)
                    c.shade(Rect::new(x - 2, y, w + 4, 17), l.line, 170);
                    c.shade(Rect::new(x - 4, y + 1, 2, 15), l.line, 170);
                    c.shade(Rect::new(x + w + 2, y + 1, 2, 15), l.line, 170);
                }
                c.text(x, y, t, if on { l.on_accent } else { 0xffffff });
            }
        }
        self.draw_prints(c);
        self.pets.iter().filter(|k| self.layer(k) == 0).for_each(|k| k.draw(c, l));
        // the weather and the news
        for (r, title, text) in self.tile_rects() {
            if Rect::new(r.x, r.y, r.w + SHADOW, r.h + SHADOW).hits(c.clip()) {
                let glass = self.lift(c, r);
                c.shadow(r, corner(r), SHADOW, l.line);
                self.raised(c, r, l);
                c.text(r.x + 14, r.y + 7, title, l.accent);
                for (i, t) in text.iter().enumerate() {
                    c.text(r.x + 14, r.y + 26 + 17 * i as i32, t, l.text);
                }
                self.lay(c, glass, l);
            }
        }
    }
    /// The weather and the news: where, the heading and the lines.
    fn tile_rects(&self) -> Vec<(Rect, &String, Vec<String>)> {
        let (a, w, mut v) = (self.work(), 280, vec![]);
        let mut y = a.y + 14;
        for (title, lines) in &self.tiles {
            let text: Vec<String> = lines.iter().flat_map(|t| { let mut v = wrap(t, w - 28); v.truncate(2); v }).take(14).collect();
            let r = Rect::new(a.right() - w - 16, y, w, 34 + 17 * text.len() as i32);
            if r.bottom() > a.bottom() - 10 {
                break;
            }
            y = r.bottom() + 14;
            v.push((r, title, text));
        }
        v
    }

    fn draw_rail(&self, c: &mut Canvas, l: &Look) {
        let b = self.rail_box();
        // (as glass, it is one that goes on beyond the screen: only the side towards the windows is an edge)
        let on = |b: Rect, n: i32| match self.side {
            Side::Left => Rect::new(b.x - n, b.y - n, b.w + n, b.h + 2 * n),
            Side::Right => Rect::new(b.x, b.y - n, b.w + n, b.h + 2 * n),
            Side::Top => Rect::new(b.x - n, b.y - n, b.w + 2 * n, b.h + n),
            Side::Bottom => Rect::new(b.x - n, b.y, b.w + 2 * n, b.h + n),
        };
        let glass = self.glass.lift(c, on(b, 60), 0, b);
        c.fill(b, l.panel);
        // a light and a dark line towards the windows
        let edge = |n: i32, w: i32| match self.side {
            Side::Left => Rect::new(b.right() - n - w, 0, w, b.h),
            Side::Right => Rect::new(b.x + n, 0, w, b.h),
            Side::Top => Rect::new(0, b.bottom() - n - w, b.w, w),
            Side::Bottom => Rect::new(0, b.y + n, b.w, w),
        };
        c.fill(edge(0, 1), rim(l));
        let up = self.upright();
        let front = self.windows.iter().find(|w| Some(w.id) == self.focus).map(|w| w.app.clone());
        for (r, hit) in self.rail() {
            let over = self.hover_rail.as_ref() == Some(&hit);
            match hit {
                Hit::Programs => {
                    let open = matches!(self.pop, Some(Pop::Launcher(_)));
                    if open || over {
                        c.chip(Rect::new(r.x + 6, r.y + if up { 6 } else { 8 }, 41, 38), if open { l.well } else { mix(l.panel, l.edge, 200) });
                    }
                    icons::logo(c, r.x + 13, r.y + if up { 13 } else { 15 }, 4, crate::look::sign(l));
                    c.fill(if up { Rect::new(r.x + 12, 50, 29, 1) } else { Rect::new(56, r.y + 12, 1, 30) }, rim(l));
                }
                Hit::App(a) => {
                    let runs = self.windows.iter().filter(|w| w.app == a).count() as i32;
                    let is = front.as_ref() == Some(&a);
                    let b = if up { Rect::new(r.x + 6, r.y + 1, 41, 40) } else { Rect::new(r.x + 1, r.y + 7, 40, 40) };
                    if is || over {
                        c.chip(b, if is { l.well } else { mix(l.panel, l.edge, 200) });
                    }
                    let (sign, cat) = self.app(&a).map(|k| (k.sign.clone(), k.cat.clone())).or_else(|| self.windows.iter().find(|w| w.app == a).map(|w| (w.sign.clone(), w.cat.clone())))
                        .unwrap_or_else(|| (a.chars().take(2).collect(), "more".into()));
                    match self.windows.iter().find(|w| w.app == a) {
                        Some(w) if w.page.is_none() => w.icon(c, b.x + 4 + up as i32, b.y + 4, 2),
                        _ => icons::draw(c, b.x + 4 + up as i32, b.y + 4, 2, &a, &sign, &cat),
                    }
                    // one mark at the edge for every window
                    let n = runs.min(4);
                    for i in 0..n {
                        let k = PIN / 2 - n * 4 + 1 + i * 8;
                        let q = match self.side {
                            Side::Left => Rect::new(0, r.y + k, 4, 6),
                            Side::Right => Rect::new(r.right() - 4, r.y + k, 4, 6),
                            Side::Top => Rect::new(r.x + k, 0, 6, 4),
                            Side::Bottom => Rect::new(r.x + k, r.bottom() - 4, 6, 4),
                        };
                        c.fill(q, if is { l.accent } else { l.dim });
                    }
                }
                Hit::Space(n) => {
                    let used = self.windows.iter().any(|w| w.space == n);
                    c.round(r, 4, rim(l));
                    c.round(r.inset(1), 4, if n == self.space { l.accent } else if over { l.edge } else { l.well });
                    if used {
                        c.fill(Rect::new(r.x + 6, r.y + 6, 5, 5), if n == self.space { l.on_accent } else { l.dim });
                    }
                }
                Hit::Status => {
                    if over {
                        c.chip(Rect::new(r.x + 3, r.y + if up { 0 } else { 6 }, 48, if up { r.h } else { 42 }), mix(l.panel, l.edge, 200));
                    }
                    self.draw_status(c, r.x + 6, r.y + if up { 9 } else { 20 }, l);
                }
                Hit::Clock => {
                    if over {
                        c.chip(if up { Rect::new(r.x + 3, r.y, 48, r.h - 3) } else { Rect::new(r.x + 2, r.y + 3, r.w - 6, r.h - 6) }, mix(l.panel, l.edge, 200));
                    }
                    let t = sys::now();
                    let hour = if crate::look::twelve() { (t.hour + 11) % 12 + 1 } else { t.hour };
                    for (i, n) in [hour, t.min].into_iter().enumerate() {
                        let s = format!("{:02}", n);
                        let tw = 2 * text_width(&s);
                        let (x, y) = if up { (r.x + (r.w - tw) / 2, r.y + 2 + 28 * i as i32) } else { (if i == 0 { r.x + r.w / 2 - tw - 4 } else { r.x + r.w / 2 + 4 }, r.y + 3) };
                        c.text_big(x, y, &s, if i == 0 { l.text } else { l.accent }, 2);
                    }
                    let s = if self.set_on("seconds") { format!("{:02} s", t.sec) } else { format!("{} {}", &DAYS[t.weekday.clamp(0, 6) as usize][..2], t.day) };
                    c.text_center(Rect::new(r.x, r.bottom() - if up { 24 } else { 20 }, r.w, 16), &s, l.dim);
                }
            }
        }
        self.glass.lay(c, glass, &[l.panel], rim(l), [l.text, l.dim]);
    }

    /// Network, battery and loudness, 14 pixels each.
    fn draw_status(&self, c: &mut Canvas, x: i32, y: i32, l: &Look) {
        let [net, bat, _, vol, _] = &self.status;
        let on = !net.is_empty() && !net.to_lowercase().contains("offline") && !net.to_lowercase().starts_with("no ");
        for i in 0..4 {
            c.fill(Rect::new(x + i * 3, y + 9 - i * 3, 2, 3 + i * 3), if on { l.text } else { mix(l.panel, l.dim, 120) });
        }
        let v = vol.parse::<i32>().ok();
        let s = x + 29;
        c.fill(Rect::new(s, y + 4, 3, 4), l.text);
        for i in 0..3 {
            c.fill(Rect::new(s + 3 + i, y + 3 - i, 1, 6 + 2 * i), l.text);
        }
        for (i, least) in [1, 34, 67].into_iter().enumerate() {
            if v.is_some_and(|v| v >= least) {
                let i = i as i32;
                c.fill(Rect::new(s + 7 + i * 3, y + 4 - i, 1, 4 + 2 * i), l.text);
            }
        }
        if v.is_none() {
            c.line(s + 8, y + 3, s + 13, y + 8, 0xe0455a);
            c.line(s + 13, y + 3, s + 8, y + 8, 0xe0455a);
        }
        let charging = bat.ends_with('+');
        if let Ok(p) = bat.trim_end_matches('+').trim_end_matches('%').parse::<i32>() {
            let b = Rect::new(x + 14, y + 1, 11, 11);
            c.frame(b, 1, l.text);
            c.fill(Rect::new(b.x + 3, b.y - 2, 5, 2), l.text);
            let n = (p.clamp(0, 100) * 7 + 50) / 100;
            c.fill(Rect::new(b.x + 2, b.bottom() - 2 - n, 7, n), if charging { 0x5cb85c } else if p <= 15 { 0xe0455a } else { l.accent });
        }
    }

    /// What the thing under the pointer is called, and what it does.
    fn draw_tip(&self, c: &mut Canvas, l: &Look) {
        let Some((b, t, more)) = self.tip() else { return };
        if self.hover_part.is_some() {
            c.chip_line(b, l.line, l.accent);
            c.text(b.x + 9, b.y + 4, &t, l.on_accent);
            return;
        }
        let glass = self.lift(c, b);
        c.chip_line(b, l.line, l.panel);
        c.fill(Rect::new(b.x + 1, b.y + corner(b).max(3), 3, b.h - 2 * corner(b).max(3)), l.accent);
        c.text(b.x + 11, b.y + 4, &t, l.text);
        c.text(b.x + 11, b.y + 21, &more, l.dim);
        self.glass.lay(c, glass, &[l.panel], l.line, [l.text, l.dim]);
    }
    fn tip_rect(&self) -> Option<Rect> {
        self.tip().filter(|_| self.pop.is_none()).map(|t| t.0)
    }
    /// The words beside what the pointer rests on: where, and which.
    fn tip(&self) -> Option<(Rect, String, String)> {
        if let Some((id, p)) = self.hover_part {
            let w = self.windows.iter().find(|w| w.id == id)?;
            let t = match p { Part::Close => "Close", Part::Max if w.restore.is_some() => "As large as before", Part::Max => "As large as the screen", Part::Min => "Put away (it stays in the dock)", _ => return None };
            let n = text_width(t) + 18;
            return Some((Rect::new((w.rect.right() - n - 4).max(0), w.rect.y + FRAME.1 + 4, n, 24), t.into(), String::new()));
        }
        let hit = self.hover_rail.as_ref().filter(|_| self.set_on("dock_tips"))?;
        let (r, _) = self.rail().into_iter().find(|(_, h)| h == hit)?;
        let (t, more) = match hit {
            Hit::Programs => ("Programs".to_string(), "Everything this computer can do".to_string()),
            Hit::App(a) => match self.app(a) {
                Some(k) => (k.name.clone(), k.help.clone()),
                None => (self.windows.iter().find(|w| w.app == *a).map(|w| w.title.clone()).unwrap_or(a.clone()), String::new()),
            },
            Hit::Space(n) => (format!("Desktop {}", n + 1), "Four desktops: room for more windows".into()),
            Hit::Status => (if self.status[0].is_empty() { "Network and sound".into() } else { self.status[0].clone() }, "Loudness, night light, Wi-Fi, power".into()),
            Hit::Clock => {
                let t = sys::now();
                (format!("{}, {} {}", DAYS[t.weekday.clamp(0, 6) as usize], t.day, MONTHS[t.month.clamp(0, 11) as usize]), "Click for the calendar".into())
            }
        };
        let (t, more) = (fit(&t, 300), fit(&more, 300));
        let w = text_width(&t).max(text_width(&more)) + 20;
        let h = if more.is_empty() { 24 } else { 42 };
        let b = self.beside(if self.upright() { Rect::new(r.x, r.y + (r.h - h) / 2, w, h) } else { Rect::new(r.x + (r.w - w) / 2, r.y, w, h) }, w, h);
        Some((b, t, more))
    }

    fn draw_pop(&self, c: &mut Canvas, r: Rect, l: &Look) {
        match &self.pop {
            Some(Pop::Launcher(p)) => self.draw_launcher(c, r, p, l),
            Some(Pop::Clips(sel)) => self.draw_clips(c, r, *sel, l),
            Some(Pop::Windows(o)) => self.draw_windows(c, o, l),
            Some(Pop::Menu(m)) => {
                for (i, (t, _)) in m.items.iter().enumerate() {
                    let q = Rect::new(r.x + 5, r.y + 5 + i as i32 * ROW, r.w - 10, ROW);
                    if t == "-" {
                        c.fill(Rect::new(q.x + 6, q.y + ROW / 2, q.w - 12, 1), mix(l.panel, l.text, 40));
                        continue;
                    }
                    let on = m.sel == Some(i);
                    if on {
                        c.chip(q, l.accent);
                    }
                    c.text_fit(q.x + 9, q.y + 4, q.w - 18, t, if on { l.on_accent } else { l.text });
                }
            }
            Some(Pop::Quick) => self.draw_quick(c, r, l),
            Some(Pop::Calendar(m)) => {
                let t = sys::now();
                let n = (t.year + 1900) * 12 + t.month + m;
                let (year, month) = (n.div_euclid(12), n.rem_euclid(12));
                c.text_center(Rect::new(r.x, r.y + 10, r.w, 16), &format!("{} {}", MONTHS[month as usize], year), l.text);
                c.text(r.x + 14, r.y + 10, "←", l.accent);
                c.text(r.right() - 14 - text_width("→"), r.y + 10, "→", l.accent);
                let cell = |i: i32| Rect::new(r.x + 12 + i % 7 * 34, r.y + 58 + i / 7 * 30, 34, 28);
                let monday = self.setting("week").clamp(0, 1) as usize;
                for i in 0..7 {
                    c.text_center(Rect::new(cell(i).x, r.y + 36, 34, 16), &DAYS[(i as usize + monday) % 7][..2], l.dim);
                }
                let first = (first_weekday(year, month) + 1 - monday as i32) % 7;
                for d in 1..=month_days(year, month) {
                    let q = cell(first + d - 1);
                    let today = *m == 0 && d == t.day;
                    if today {
                        c.chip(q.inset(1), l.accent);
                    }
                    c.text_center(q, &d.to_string(), if today { l.on_accent } else if [0, 6].contains(&((first + d - 1 + monday as i32) % 7)) { l.accent } else { l.text });
                }
            }
            Some(Pop::Question(q)) => {
                c.text(r.x + 18, r.y + 14, &q.title, l.accent);
                for (i, t) in wrap(&q.text, 340).iter().enumerate() {
                    c.text(r.x + 18, r.y + 40 + 17 * i as i32, t, l.text);
                }
                let (yes, no) = Desk::answers(r);
                button(c, yes, &q.yes, l, q.sel);
                button(c, no, "Cancel", l, !q.sel);
            }
            Some(Pop::Switcher(v, on)) => {
                let shown = ((r.h - 16) / 40) as usize;
                let top = (on + 1).saturating_sub(shown);
                for (i, id) in v.iter().enumerate().skip(top).take(shown) {
                    let Some(w) = self.windows.iter().find(|w| w.id == *id) else { continue };
                    let q = Rect::new(r.x + 8, r.y + 8 + (i - top) as i32 * 40, r.w - 16, 38);
                    if i == *on {
                        c.chip(q, l.accent);
                    }
                    w.icon(c, q.x + 6, q.y + 3, 2);
                    crate::words::raw(|| c.text_fit(q.x + 48, q.y + 11, q.w - 60, &w.title, if i == *on { l.on_accent } else { l.text }));
                }
            }
            None => {}
        }
    }

    fn draw_launcher(&self, c: &mut Canvas, r: Rect, p: &Launcher, l: &Look) {
        let found = self.found(p);
        let f = Rect::new(r.x + 12, r.y + 11, r.w - 24, 28);
        well(c, f, l);
        icons::draw(c, f.x + 7, f.y + 6, 1, "Find", "", "");
        let x = if p.query.is_empty() { f.x + 30 } else { c.text(f.x + 30, f.y + 6, &p.query, l.text) };
        c.fill(Rect::new(x + 1, f.y + 6, 2, 16), l.accent);
        if p.query.is_empty() {
            c.text(f.x + 38, f.y + 6, "Type what you want: a program, a file, a question, 12*7…", l.dim);
        }
        for (row, i) in self.shown_cats().into_iter().enumerate() {
            let (_, name, icon) = CATEGORIES[i];
            let q = Rect::new(r.x + 10, r.y + 46 + row as i32 * 30, 122, 28);
            if q.bottom() > r.bottom() - 60 {
                break;
            }
            let on = i == p.cat && p.query.is_empty();
            if on {
                c.chip(q, l.accent);
            }
            icons::draw(c, q.x + 6, q.y + 6, 1, icon, "", CATEGORIES[i].0);
            c.text(q.x + 29, q.y + 6, name, if on { l.on_accent } else { l.text });
        }
        let ((g, cols, rows), tile) = (self.launcher_grid(), self.tile());
        let low = r.y + 46 + self.shown_cats().len() as i32 * 30;
        if r.bottom() - 64 - low > 98 {
            let name = easy::first_name();
            c.text_center(Rect::new(r.x + 8, low + 62, 126, 16), easy::greeting(), l.dim);
            c.text_center(Rect::new(r.x + 8, low + 79, 126, 16), &fit(&name, 124), l.accent);
            crate::face::draw(c, self.me_box(), &name, l);
        }
        if let Some(t) = worked_out(&p.query) {
            let t = format!("= {}", t);
            c.text(f.right() - text_width(&t) - 12, f.y + 6, &t, l.accent);
        }
        let old = c.push_clip(g);
        for (i, a) in found.iter().enumerate().skip(p.top * cols).take(cols * rows) {
            let k = (i - p.top * cols) as i32;
            let q = Rect::new(g.x + k % cols as i32 * tile.0, g.y + k / cols as i32 * tile.1, tile.0 - 4, tile.1 - 4);
            let on = i == p.sel;
            if tile != TILE {
                // what one may want to do: large, with a word about it
                c.chip(q, if on { l.accent } else { mix(l.panel, l.edge, 90) });
                icons::draw(c, q.x + 10, q.y + 9, 2, &a.id, &a.sign, &a.cat);
                c.text_fit(q.x + 52, q.y + 9, q.w - 58, &a.name, if on { l.on_accent } else { l.text });
                c.text_fit(q.x + 52, q.y + 27, q.w - 58, &a.help, if on { mix(l.on_accent, l.accent, 60) } else { l.dim });
                continue;
            }
            if on {
                c.chip(q, l.accent);
            }
            icons::draw(c, q.x + (q.w - 32) / 2, q.y + 4, 2, icon_of(a), &a.sign, &a.cat);
            for (n, t) in name_lines(&a.name, q.w - 4).iter().enumerate() {
                c.text(q.x + (q.w - text_width(t)) / 2, q.y + 39 + 15 * n as i32, t, if on { l.on_accent } else { l.text });
            }
        }
        c.set_clip(old);
        if found.is_empty() {
            c.text_center(g, if p.query.is_empty() { "Nothing here yet" } else if worked_out(&p.query).is_some() { "Enter copies the result" } else { "Nothing found" }, l.dim);
        }
        let lines = found.len().div_ceil(cols) as i32;
        if lines > rows as i32 {
            let b = Rect::new(g.right() + 2, g.y, 5, rows as i32 * tile.1);
            let h = b.h * rows as i32 / lines;
            c.fill(b, l.well);
            c.fill(Rect::new(b.x, b.y + (b.h - h) * p.top as i32 / (lines - rows as i32), b.w, h), l.dim);
        }
        let b = Rect::new(r.x + 12, r.bottom() - 62, r.w - 24, 20);
        c.fill(Rect::new(b.x, b.y - 2, b.w, 1), mix(l.panel, l.dim, 80));
        if let Some(a) = found.get(p.sel) {
            c.text_fit(b.x + 2, b.y + 3, b.w - 4, &a.help, l.dim);
        }
        for (q, (t, _)) in Desk::power_rects(r).into_iter().zip(&POWER) {
            button(c, q, t, l, false);
        }
    }

    // --- the pointer -------------------------------------------------------------------------------------
    /// 0 the arrow; 1 to 4 for edges that can be pulled: ↔, ↕ and the two slopes.
    fn shape(&self) -> u8 {
        let e = match self.drag {
            Some(Drag::Size { edges, .. }) => edges,
            Some(_) => return 0,
            None if self.pop.is_some() || self.rail_box().contains(self.pointer.0, self.pointer.1) => return 0,
            None => match self.at(self.pointer.0, self.pointer.1) {
                Some((_, Part::Edge(e))) => e,
                _ => return 0,
            },
        };
        match e {
            1 | 2 => 1,
            4 | 8 => 2,
            5 | 10 => 3,
            _ => 4,
        }
    }

    fn pointer_size(&self) -> i32 {
        self.settings.int("pointer", 1).clamp(1, 5)
    }

    /// The pointer for an X server: its size, the point that counts, and its
    /// dots (light ones are true). None: there is none to be seen.
    pub fn x_pointer(&self) -> Option<(i32, i32, (i32, i32), Vec<(i32, i32, bool)>)> {
        if self.saver.is_some() || self.lock.is_some() {
            return None;
        }
        let (shape, n) = (self.shape(), self.pointer_size() * self.scale.max(1));
        let art = [ARROW, WIDE, WIDE, SLOPE, SLOPE][shape as usize];
        let (w, h) = (art.lines().map(str::len).max().unwrap_or(1) as i32, art.lines().count() as i32);
        let (tw, th) = if shape == 2 { (h, w) } else { (w, h) };
        let mut dots = vec![];
        for (j, row) in art.lines().enumerate() {
            for (i, ch) in row.bytes().enumerate().filter(|(_, b)| *b != b' ') {
                let (i, j) = (i as i32, j as i32);
                let (i, j) = match shape { 2 => (j, i), 4 => (w - 1 - i, j), _ => (i, j) };
                dots.push((i * n, j * n, ch != b'#'));
            }
        }
        Some((n, tw.max(th) * n, if shape == 0 { (0, 0) } else { (tw * n / 2, th * n / 2) }, dots))
    }

    /// Draw the pointer on `c`; gives the place it takes.
    fn draw_pointer(&self, c: &mut Canvas, shape: u8) -> Rect {
        let art = [ARROW, WIDE, WIDE, SLOPE, SLOPE][shape as usize];
        let (w, h) = (art.lines().map(str::len).max().unwrap_or(1) as i32, art.lines().count() as i32);
        let n = self.pointer_size();
        let (x, y) = self.pointer;
        let (tw, th) = if shape == 2 { (h, w) } else { (w, h) };
        let o = if shape == 0 { (x, y) } else { (x - tw * n / 2, y - th * n / 2) };
        for (j, row) in art.lines().enumerate() {
            for (i, ch) in row.bytes().enumerate().filter(|(_, b)| *b != b' ') {
                let (i, j) = (i as i32, j as i32);
                let (i, j) = match shape { 2 => (j, i), 4 => (w - 1 - i, j), _ => (i, j) };
                c.fill(Rect::new(o.0 + i * n, o.1 + j * n, n, n), if ch == b'#' { 0x0f0d1c } else { 0xffffff });
            }
        }
        Rect::new(o.0, o.1, tw * n, th * n).and(self.all())
    }

    /// What was drawn last, without the pointer.
    pub fn picture(&self) -> &Canvas {
        &self.canvas
    }

    /// Everything new on the screen: `show` gets the picture with the pointer
    /// in it, and each place that changed.
    pub fn render(&mut self, mut show: impl FnMut(&Canvas, Rect)) {
        let mut todo = self.compose();
        let shape = self.shape();
        let mut c = std::mem::replace(&mut self.canvas, Canvas::new(1, 1));
        // windows on their way (motion.rs): over the picture, and put back after
        let (zoomed, places) = if self.zooming() { self.draw_zooms(&mut c, Instant::now()) } else { (vec![], vec![]) };
        todo.extend(places);
        let hide = self.lock.is_some() || self.saver.is_some();
        // The screen keeps no pointer of its own: put back what is under it after.
        let n = 20 * self.pointer_size();
        let near = Rect::new(self.pointer.0 - n, self.pointer.1 - n, 2 * n, 2 * n).and(self.all());
        let under: Vec<Color> = (near.y..near.bottom()).flat_map(|y| (y * c.w + near.x) as usize..(y * c.w + near.right()) as usize).map(|i| c.px[i]).collect();
        let now = if hide || self.no_pointer { Rect::default() } else { self.draw_pointer(&mut c, shape) };
        if (now, shape) != self.shown {
            todo.push(self.shown.0);
            todo.push(now);
            self.shown = (now, shape);
        }
        for r in todo.into_iter().filter(|r| !r.empty()) {
            show(&c, r);
        }
        c.blit(&under, near.w, near.h, near.x, near.y);
        for (i, p) in zoomed.into_iter().rev() {
            c.px[i] = p;
        }
        self.canvas = c;
    }

    /// The text of the window in front (for the tests).
    pub fn dump(&mut self) -> String {
        if let Some(k) = &self.lock {
            return k.dump();
        }
        if let Some(n) = self.focused().and_then(|w| w.native()) {
            return n.dump();
        }
        self.focused().and_then(|w| w.term()).map_or(String::new(), |t| t.term.dump())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk(w: i32, h: i32) -> (Desk, std::sync::MutexGuard<'static, ()>) {
        let one = crate::natives::tests_home();
        let home = home();
        // (one of its own: the last test's desktop takes its away when it ends,
        // and that may be after this one began)
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut d = Desk::new(w, h, home.join(format!("sock{}", n)));
        d.kilobyte = false;
        d.tick();
        d.compose();
        (d, one)
    }

    fn click(d: &mut Desk, x: i32, y: i32, b: u8) {
        d.input(Input::Move(x, y));
        d.input(Input::Button(b, true));
        d.input(Input::Button(b, false));
    }

    fn key(d: &mut Desk, s: &str) {
        d.input(Input::Key(Key::parse(s).unwrap()));
    }

    fn until(d: &mut Desk, done: impl Fn(&mut Desk) -> bool) -> bool {
        // (much longer than it takes: the computers that test this are slow at times)
        let end = Instant::now() + Duration::from_secs(90);
        while Instant::now() < end {
            d.tick();
            if done(d) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn sh(d: &mut Desk, cmd: &str) -> u32 {
        d.open_term("Test", "Test", "S", &["sh".into(), "-c".into(), cmd.into()], None)
    }

    #[test]
    fn quick_settings_have_wifi_and_bluetooth() {
        let (mut d, _one) = desk(1024, 768);
        // what the helper says, as the desktop reads it
        let w = parse_wifi("state\tON\tHome\nnet\t-50\t1\t1\t1\tHome\nnet\t-71\t1\t0\t0\tCafe Ünal\nnet\t-80\t0\t0\t0\tFree\n");
        assert_eq!((w.state.as_str(), w.now.as_str(), w.nets.len()), ("ON", "Home", 3));
        assert!(w.nets[1].secured && !w.nets[1].known && w.nets[1].ssid == "Cafe Ünal" && bars(w.nets[1].dbm) == 2);
        let b = parse_bt("state\tON\ndev\t0\t1\tF4:9D:8A:28:8D:6C\tPhones\ndev\t1\t0\tAA:BB:CC:DD:EE:FF\tMouse\n");
        assert_eq!((b.devs[0].name.as_str(), b.devs[1].name.as_str()), ("Mouse", "Phones"));
        d.open_quick();
        d.quick.wifi = Some(w);
        d.quick.bt = Some(b);
        let r = d.pop_rect().unwrap();
        d.compose();
        // the arrow of the Wi-Fi tile opens its page; a network that wants a password asks for it
        let [wt, _] = Desk::quick_tiles(r);
        click(&mut d, wt.right() - 10, wt.y + 20, 1);
        assert_eq!(d.quick.page, QPage::Wifi);
        let r = d.pop_rect().unwrap();
        d.compose();
        let q = Desk::quick_list_at(r, 1, None);
        click(&mut d, q.x + 50, q.y + 10, 1);
        assert_eq!(d.quick.pass.as_ref().map(|p| p.0.as_str()), Some("Cafe Ünal"));
        for k in ["s", "h", "o", "r", "t", "enter"] {
            key(&mut d, k);
        }
        // (too short: it says so, and keeps what was typed)
        assert!(d.quick.said.contains("8 characters") && d.quick.pass.as_ref().unwrap().1.get() == "short");
        for k in ["1", "2", "3", "enter"] {
            key(&mut d, k);
        }
        assert!(d.quick.pass.is_none() && d.quick.busy == "Joining Cafe Ünal");
        // a password that is wrong comes back to the field
        d.quick_news(QuickNews::Done("fail\tpassword".into()));
        assert!(d.quick.pass.is_some() && d.quick.busy.is_empty());
        // Esc: away from the field, then back to the first page, then closed
        key(&mut d, "esc");
        assert!(d.quick.pass.is_none() && d.quick.page == QPage::Wifi && d.pop.is_some());
        key(&mut d, "esc");
        assert!(d.quick.page == QPage::Main && d.pop.is_some());
        // Bluetooth: a click on a device connects it
        let [_, bt] = Desk::quick_tiles(d.pop_rect().unwrap());
        click(&mut d, bt.right() - 10, bt.y + 20, 1);
        assert_eq!(d.quick.page, QPage::Bt);
        d.compose();
        let q = Desk::quick_list_at(d.pop_rect().unwrap(), 1, None);
        click(&mut d, q.x + 50, q.y + 10, 1);
        assert_eq!(d.quick.busy, "Connecting Phones");
        d.quick_news(QuickNews::Done("ok\tsound".into()));
        assert!(d.quick.said.contains("sound goes there"));
        key(&mut d, "esc");
        key(&mut d, "esc");
        assert!(d.pop.is_none());
    }

    #[test]
    fn the_screen_goes_off_and_locks() {
        let (mut d, _one) = desk(900, 700);
        let dark = |d: &mut Desk| std::mem::take(&mut d.wants).into_iter().filter_map(|w| match w { Want::Dark(on) => Some(on), _ => None }).collect::<Vec<_>>();
        let ago = |m: u64| Instant::now().checked_sub(Duration::from_secs(m * 60 + 5)).unwrap();
        // never: nothing happens
        d.change("screen_off", "0");
        d.last_input = ago(90);
        d.idle();
        assert!(!d.asleep && d.lock.is_none() && dark(&mut d).is_empty());
        // after 2 minutes: locked and off
        d.change("screen_off", "2");
        d.last_input = ago(1);
        d.idle();
        assert!(!d.asleep);
        d.last_input = ago(2);
        d.idle();
        assert!(d.asleep && d.lock.is_some() && dark(&mut d) == [true]);
        // a key brings it back, to the lock screen, and is not typed there
        key(&mut d, "x");
        assert!(!d.asleep && d.lock.is_some() && dark(&mut d) == [false]);
        assert!(!d.lock.as_ref().unwrap().dump().contains('x'));
        // without locking
        d.lock = None;
        d.change("screen_off_lock", "0");
        d.last_input = ago(2);
        d.idle();
        assert!(d.asleep && d.lock.is_none());
        d.settings.unset("screen_off");
        d.settings.unset("screen_off_lock");
    }

    #[test]
    fn the_darkest_brightness_is_off() {
        let (mut d, _one) = desk(900, 700);
        let dark = |d: &mut Desk| std::mem::take(&mut d.wants).into_iter().filter_map(|w| match w { Want::Dark(on) => Some(on), _ => None }).collect::<Vec<_>>();
        d.light_at = Some((6, Instant::now()));
        d.extra_key(Extra::Dimmer, false);
        assert_eq!((d.light_at.unwrap().0, d.dark, dark(&mut d)), (3, false, vec![]));
        // one step more: off, and it stays off whatever else is pressed
        d.extra_key(Extra::Dimmer, false);
        assert!(d.dark && dark(&mut d) == [true]);
        d.extra_key(Extra::Dimmer, true);
        key(&mut d, "a");
        assert!(d.dark && dark(&mut d).is_empty());
        // brighter: on again, at the lowest light
        d.extra_key(Extra::Brighter, false);
        assert_eq!((d.light_at.unwrap().0, d.dark, dark(&mut d)), (3, false, vec![false]));
        d.extra_key(Extra::Brighter, false);
        assert_eq!(d.light_at.unwrap().0, 6);
    }

    #[test]
    fn nothing_goes_under_a_notch() {
        let (mut d, _one) = desk(1280, 832);
        d.notch = Rect::new(560, 0, 160, 34);
        for side in [Side::Left, Side::Right, Side::Bottom, Side::Top] {
            d.side = side;
            let w = d.work();
            assert!(w.y >= 34 && w.bottom() <= 832, "{:?}: {:?}", side, w);
            let b = d.rail_box();
            // (at the top the dock holds the notch, as a Mac's menu bar does)
            assert!(!b.hits(d.notch) || matches!(side, Side::Left | Side::Right | Side::Top), "{:?}: {:?}", side, b);
            // (the dock's own buttons, too)
            assert!(d.rail().iter().all(|(r, _)| !r.hits(d.notch)), "{:?}", side);
        }
        // the side docks use the whole height
        d.side = Side::Left;
        assert_eq!((d.rail_box().y, d.rail_box().h), (0, 832));
        // new and maximised windows are below it
        d.open_native("mb:calc", None);
        let id = d.focus.unwrap();
        assert!(d.win(id).unwrap().rect.y >= 34);
        d.maximise(id);
        assert!(d.win(id).unwrap().rect.y >= 34);
        // at the top: in the notch's row, its buttons round it, windows below
        d.side = Side::Top;
        assert_eq!(d.rail_box(), Rect::new(0, 0, 1280, RAIL));
        assert_eq!(d.work().y, RAIL);
        for k in 0..14 {
            d.pins.push(format!("app{}", k));
        }
        let apps: Vec<Rect> = d.rail().into_iter().filter(|(_, h)| matches!(h, Hit::App(_))).map(|(r, _)| r).collect();
        assert!(apps.iter().any(|r| r.x >= d.notch.right()) && apps.iter().all(|r| !r.hits(d.notch)));
        d.pins.truncate(d.pins.len() - 14);
        // the notch hidden: a black band, everything below it
        d.change("notch_show", "0");
        assert_eq!((d.band(), d.rail_box().y, d.work().y), (34, 34, 34 + RAIL));
        d.side = Side::Left;
        assert_eq!((d.rail_box().y, d.rail_box().h), (34, 832 - 34));
        d.hurt_all();
        d.compose();
        assert!(d.canvas.px[(10 * 1280 + 300) as usize] & 0xffffff == 0 && d.canvas.px[(10 * 1280 + 10) as usize] & 0xffffff == 0);
        d.settings.unset("notch_show");
        // without a notch, nothing changes
        d.notch = Rect::default();
        assert_eq!(d.work(), Rect::new(RAIL, 0, 1280 - RAIL, 832));
    }

    #[test]
    fn two_screens_each_have_their_windows() {
        // a laptop (1000 x 600) and a smaller monitor at its right
        let (mut d, _one) = desk(1600, 600);
        d.side = Side::Left;
        d.set_screens(vec![Rect::new(0, 0, 1000, 600), Rect::new(1000, 0, 600, 500)]);
        let (one, two) = (Rect::new(RAIL, 0, 1000 - RAIL, 600), Rect::new(1000, 0, 600, 500));
        assert_eq!((d.work_at(10, 10), d.work_at(1300, 100), d.work_at(1300, 590)), (one, two, two));
        // a new window opens where the pointer is; maximised it fills that monitor
        d.input(Input::Move(1300, 200));
        d.open_native("mb:calc", None);
        let id = d.focus.unwrap();
        assert!(two.contains(d.win(id).unwrap().rect.x, d.win(id).unwrap().rect.y));
        d.maximise(id);
        assert_eq!(d.win(id).unwrap().rect, two);
        d.maximise(id);
        // dragged to the desktop's right edge: the right half of that monitor
        let r = d.win(id).unwrap().rect;
        d.input(Input::Move(r.x + 40, r.y + 10));
        d.input(Input::Button(1, true));
        d.input(Input::Move(1599, 300));
        d.input(Input::Button(1, false));
        assert_eq!(d.win(id).unwrap().rect, Rect::new(1300, 0, 300, 500));
        // between the two monitors nothing snaps
        d.maximise(id);
        let r = d.win(id).unwrap().rect;
        d.input(Input::Move(r.x + 40, r.y + 10));
        d.input(Input::Button(1, true));
        d.input(Input::Move(999, 300));
        d.input(Input::Move(1001, 300));
        assert!(d.snap.is_none());
        d.input(Input::Button(1, false));
        // the keys put it in the halves of its monitor
        key(&mut d, "super+left");
        assert_eq!(d.win(id).unwrap().rect, Rect::new(1000, 0, 300, 500));
        // notes are on the computer's own screen
        d.note("Hello", "on the laptop", 60);
        assert!(d.note_rects().iter().all(|r| r.right() <= 1000));
        // one screen again: it all fits
        d.set_screens(vec![Rect::new(0, 0, 1600, 600)]);
        assert_eq!(d.work_at(1300, 100), d.work());
    }

    #[test]
    fn windows_grow_out_of_the_dock() {
        let (mut d, _one) = desk(1000, 700);
        let mut screen = Canvas::new(1000, 700);
        let mut show = |d: &mut Desk, screen: &mut Canvas| {
            d.render(|c, r| {
                let r = r.and(c.all());
                for y in r.y..r.bottom() {
                    let i = (y * c.w + r.x) as usize;
                    screen.px[i..i + r.w as usize].copy_from_slice(&c.px[i..i + r.w as usize]);
                }
            })
        };
        show(&mut d, &mut screen);
        d.open_native("mb:calc", None);
        let id = d.focus.unwrap();
        let (to, from) = (d.win(id).unwrap().rect, d.dock_spot("mb:calc"));
        assert!(d.zooming() && from.x < RAIL && d.patience() <= 12);
        // half way: outlines on the screen, between the dock and the window
        d.zooms[0].start = Instant::now() - Duration::from_millis(60);
        show(&mut d, &mut screen);
        let ink = d.look.accent;
        let on = (0..screen.px.len()).filter(|i| screen.px[*i] == ink && d.canvas.px[*i] != ink).count();
        assert!(on > 200, "{}", on);
        // the desktop's own picture has none of them
        let mut again = d.canvas.px.clone();
        d.hurt_all();
        d.compose();
        std::mem::swap(&mut again, &mut d.canvas.px);
        assert!(again == d.canvas.px);
        if let Some(dir) = std::env::var_os("MB_SHOT") {
            for (k, ms) in [30u64, 90, 150, 210].iter().enumerate() {
                d.zooms.clear();
                d.zoom(from, to);
                d.zooms[0].start = Instant::now() - Duration::from_millis(*ms);
                show(&mut d, &mut screen);
                crate::png::save(&std::path::Path::new(&dir).join(format!("zoom{}.png", k)), &screen.px.iter().map(|p| p & 0xffffff).collect::<Vec<_>>(), 1000, 700).unwrap();
            }
        }
        // done: the last outlines are taken away from the screen, too
        d.zooms[0].start = Instant::now() - Duration::from_secs(1);
        show(&mut d, &mut screen);
        show(&mut d, &mut screen);
        assert!(!d.zooming());
        assert!(screen.px == d.canvas.px || (0..screen.px.len()).filter(|i| screen.px[*i] != d.canvas.px[*i]).count() < 2000, "(only the pointer differs)");
        // closing goes into the dock; with motion off nothing moves
        d.close(id);
        assert!(d.zooming());
        d.zooms.clear();
        d.zoom_last.clear();
        d.change("motion", "0");
        d.open_native("mb:calc", None);
        assert!(!d.zooming());
        d.settings.unset("motion");
    }

    /// Pictures of the desktop as one sees it, to look at (MB_SHOT=folder).
    #[test]
    fn a_tour_in_pictures() {
        let Some(dir) = std::env::var_os("MB_SHOT") else { return };
        let dir = std::path::PathBuf::from(dir);
        // (MB_GERMAN=1: the same in German)
        crate::words::set_german(std::env::var_os("MB_GERMAN").is_some());
        let (mut d, _one) = desk(1280, 800);
        let shot = |d: &mut Desk, name: &str| {
            d.hurt_all();
            d.compose();
            crate::png::save(&dir.join(format!("{}.png", name)), &d.canvas.px.iter().map(|p| p & 0xffffff).collect::<Vec<_>>(), 1280, 800).unwrap();
        };
        shot(&mut d, "1-desktop");
        d.toggle_launcher();
        shot(&mut d, "2-programs");
        d.end_pop();
        d.show_pop(Pop::Calendar(0));
        shot(&mut d, "3-calendar");
        d.end_pop();
        d.open_quick();
        shot(&mut d, "4-quick");
        d.end_pop();
        d.open_native("mb:files", None);
        d.open_native("mb:calc", None);
        d.open_native("mb:settings", None);
        for _ in 0..20 {
            d.tick();
            std::thread::sleep(Duration::from_millis(20));
        }
        shot(&mut d, "5-windows");
        click(&mut d, 1200, 760, 3);
        shot(&mut d, "6-menu");
        d.end_pop();
        d.note("Update available", "Megabyte 0.2 is ready to install. It takes a minute.", 60);
        shot(&mut d, "7-note");
        d.notes.clear();
        d.switch(1);
        shot(&mut d, "8-switcher");
        d.end_pop();
        // the desktop's own menu, and a window's
        click(&mut d, 700, 740, 3);
        shot(&mut d, "9-desktop-menu");
        d.end_pop();
        let r = d.windows.last().unwrap().rect;
        click(&mut d, r.x + 120, r.y + 10, 3);
        shot(&mut d, "10-window-menu");
        d.end_pop();
        d.ask_power("poweroff");
        shot(&mut d, "11-power");
        d.end_pop();
        for id in d.windows.iter().map(|w| w.id).collect::<Vec<_>>() {
            d.close(id);
        }
        d.open_terminal(None);
        d.open_native("mb:about", None);
        for _ in 0..30 {
            d.tick();
            std::thread::sleep(Duration::from_millis(20));
        }
        shot(&mut d, "12-about-terminal");
        d.lock(None);
        shot(&mut d, "13-lock");
    }

    #[test]
    fn the_open_hard_drive_moves_on_the_desktop() {
        let (mut d, _one) = desk(400, 260);
        d.change("wallpaper", "hdd");
        assert!(until(&mut d, |d| d.hdd.is_some()), "it is painted aside");
        let r = { let a = d.hdd.as_ref().unwrap().0.area; Rect::new(a.x, a.y, a.w, a.h) };
        d.hurt_all();
        d.compose();
        let before: Vec<u32> = (r.y..r.bottom()).flat_map(|y| (r.x..r.right()).map(move |x| (y * 400 + x) as usize)).map(|i| d.canvas.px[i]).collect();
        // a moment later the platter and the arm are elsewhere
        if let Some(h) = d.hdd.as_mut() {
            h.1 = Instant::now() - Duration::from_millis(1700);
            h.2 = Instant::now();
        }
        d.tick();
        d.compose();
        let after: Vec<u32> = (r.y..r.bottom()).flat_map(|y| (r.x..r.right()).map(move |x| (y * 400 + x) as usize)).map(|i| d.canvas.px[i]).collect();
        assert!(before != after);
        // covered by a window, it rests
        d.open_native("mb:calc", None);
        let id = d.focus.unwrap();
        d.maximise(id);
        if let Some(h) = d.hdd.as_mut() {
            h.2 = Instant::now();
        }
        d.tick();
        assert!(d.hdd.as_ref().unwrap().2 > Instant::now() + Duration::from_millis(500));
        d.settings.unset("wallpaper");
    }

    #[test]
    fn only_an_outline_moves_if_so_wished() {
        let (mut d, _one) = desk(1000, 700);
        d.change("drag_full", "0");
        d.open_native("mb:calc", None);
        let id = d.focus.unwrap();
        d.zooms.clear();
        d.zoom_last.clear();
        let r = d.win(id).unwrap().rect;
        d.input(Input::Move(r.x + 40, r.y + 10));
        d.input(Input::Button(1, true));
        d.input(Input::Move(r.x + 140, r.y + 90));
        // the window stays; its outline is where it will go, and on the screen
        assert_eq!(d.win(id).unwrap().rect, r);
        assert_eq!(d.ghost, Some((id, Rect::new(r.x + 100, r.y + 80, r.w, r.h))));
        // (drawn over the picture: on the screen, not in the desktop's own picture)
        let mut screen = Canvas::new(1000, 700);
        d.render(|c, q| {
            let q = q.and(c.all());
            for y in q.y..q.bottom() {
                let i = (y * c.w + q.x) as usize;
                screen.px[i..i + q.w as usize].copy_from_slice(&c.px[i..i + q.w as usize]);
            }
        });
        // (the outline is dotted, every other pixel: one of its dots)
        let (gx, gy) = (r.x + 100 + (r.x + r.y + 180) % 2, r.y + 80);
        let at = (gy * 1000 + gx) as usize;
        assert!(screen.px[at] == d.look.text && d.canvas.px[at] != d.look.text);
        assert!(d.zooming());
        d.input(Input::Button(1, false));
        // let go: the window is there, the outline gone
        assert_eq!(d.win(id).unwrap().rect, Rect::new(r.x + 100, r.y + 80, r.w, r.h));
        assert!(d.ghost.is_none());
        // the same for its size
        let r = d.win(id).unwrap().rect;
        d.input(Input::Move(r.right() - 1, r.bottom() - 1));
        d.input(Input::Button(1, true));
        d.input(Input::Move(r.right() + 60, r.bottom() + 40));
        assert!(d.ghost.is_some_and(|g| g.1.w > r.w), "{:?}", d.ghost);
        assert_eq!(d.win(id).unwrap().rect, r);
        d.input(Input::Button(1, false));
        assert!(d.win(id).unwrap().rect.w > r.w && d.ghost.is_none());
        d.settings.unset("drag_full");
    }

    #[test]
    fn extend_notch_grows_out_of_it() {
        let (mut d, _one) = desk(1280, 832);
        // a screen without a notch: nothing while nothing goes on
        d.extend_tick();
        assert!(d.extend_rect().is_none());
        d.notch = Rect::new(560, 0, 160, 34);
        d.extend_tick();
        assert_eq!(d.extend_rect(), Some(d.notch), "at rest it is the notch");
        let shot = |d: &mut Desk, name: &str| {
            if let Some(dir) = std::env::var_os("MB_SHOT") {
                d.hurt_all();
                d.compose();
                let v: Vec<u32> = d.canvas.px.iter().map(|p| p & 0xffffff).collect();
                // (the top of the screen, twice as large)
                let (w, h) = (640, 220);
                let mut big = vec![0u32; (w * 2 * h * 2) as usize];
                for y in 0..h * 2 {
                    for x in 0..w * 2 {
                        big[(y * w * 2 + x) as usize] = v[((y / 2) * 1280 + 320 + x / 2) as usize];
                    }
                }
                crate::png::save(&std::path::Path::new(&dir).join(format!("extend-{}.png", name)), &big, w * 2, h * 2).unwrap();
            }
        };
        // volume: at the notch, not a note
        d.note("Volume", "42%", 2);
        assert!(d.notes.is_empty() && d.extend.hud.is_some());
        if let Some(h) = d.extend.hud.as_mut() {
            h.3 = Instant::now() - Duration::from_millis(900);
        }
        assert!(d.extend_rect().unwrap().h > 34);
        shot(&mut d, "volume");
        d.extend.hud = None;
        // pointed at: it opens, as a spring, to its panel
        d.input(Input::Move(640, 10));
        d.extend.hover = Some(Instant::now() - Duration::from_millis(400));
        d.extend_tick();
        assert!(d.extend.open);
        d.extend.turned = Some(Instant::now() - Duration::from_secs(2));
        let r = d.extend_rect().unwrap();
        assert_eq!((r.w, r.h), (EXT_W, 34 + EXT_H));
        shot(&mut d, "home");
        d.hurt_all();
        d.compose();
        // its pages; Focus starts and keeps the messages quiet
        let focus = d.extend.hits.iter().find(|h| h.1 == ExtHit::Page(2)).unwrap().0;
        click(&mut d, focus.x + 3, focus.y + 3, 1);
        assert_eq!(d.extend.page, 2);
        d.extend.page_at = None;
        d.hurt_all();
        d.compose();
        let start = d.extend.hits.iter().find(|h| h.1 == ExtHit::Focus).unwrap().0;
        click(&mut d, start.x + 3, start.y + 3, 1);
        assert!(d.extend.focus.is_some() && d.set_on("quiet"));
        shot(&mut d, "focus");
        // the pointer leaves: it closes, and shows the time left beside the notch
        d.input(Input::Move(640, 600));
        d.extend.leave = Some(Instant::now() - Duration::from_millis(400));
        d.extend_tick();
        d.extend.turned = Some(Instant::now() - Duration::from_secs(2));
        d.extend.side.2 = Some(Instant::now() - Duration::from_secs(2));
        assert!(!d.extend.open && d.extend_rect().unwrap().w == 160 + 2 * EXT_SIDE);
        shot(&mut d, "focus-closed");
        // stopped: as it was
        d.extend_turn(true);
        d.extend.turned = Some(Instant::now() - Duration::from_secs(2));
        d.hurt_all();
        d.compose();
        let stop = d.extend.hits.iter().find(|h| h.1 == ExtHit::Focus).unwrap().0;
        click(&mut d, stop.x + 3, stop.y + 3, 1);
        assert!(d.extend.focus.is_none() && !d.set_on("quiet"));
        // a file let go on it goes onto the shelf
        let f = home().join("Desktop/shelf-test.txt");
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        std::fs::write(&f, "x").unwrap();
        d.pointer = (640, 10);
        assert!(d.extend_drop(&f));
        assert!(d.shelf().contains(&f) && d.extend.page == 1);
        d.extend.page_at = None;
        shot(&mut d, "shelf");
        d.keep_shelf(vec![]);
        d.settings.unset("quiet");
    }

    #[test]
    fn springs_overshoot_and_settle() {
        let s = |t: f32| spring(t, 0.36, 0.78);
        assert_eq!(s(0.0), 0.0);
        assert!((0..100).map(|i| s(i as f32 / 100.0)).any(|v| v > 1.0), "a little over, as a spring");
        assert!((s(2.0) - 1.0).abs() < 0.01, "and then still");
    }

    #[test]
    fn what_was_copied_comes_back() {
        let (mut d, _one) = desk(900, 700);
        let v = Key { sym: Sym::Char('v'), mods: SUPER, repeat: false };
        d.input(Input::Key(v));
        assert!(d.pop.is_none() && d.notes.iter().any(|n| n.title == "Copied"));
        for t in ["one", "two", "  ", "three", "one"] {
            d.set_clip(t.into());
        }
        let all = |d: &Desk| d.clips.iter().map(|c| match c { Clip::Text(t) => t.clone(), Clip::Shot(..) => "shot".into() }).collect::<Vec<_>>();
        // (the same twice is one, nothing is nothing)
        assert_eq!(all(&d), ["one", "three", "two"]);
        d.open_native("mb:notes", None);
        d.open_native("mb:edit", None);
        // the third one goes where somebody types, and is the newest then
        d.input(Input::Key(v));
        d.compose();
        for k in ["down", "down", "enter"] {
            key(&mut d, k);
        }
        assert!(d.pop.is_none());
        assert_eq!((d.clip.as_str(), all(&d)), ("two", vec!["two".to_string(), "one".into(), "three".into()]));
        let id = d.focus.unwrap();
        assert!(d.win(id).unwrap().native().unwrap().dump().contains("two"));
        // with its number, with the mouse, and gone
        d.input(Input::Key(v));
        key(&mut d, "3");
        assert_eq!(d.clip, "three");
        d.input(Input::Key(v));
        key(&mut d, "delete");
        assert_eq!(all(&d), ["two", "one"]);
        let r = d.pop_rect().unwrap();
        click(&mut d, r.x + 60, r.y + 34 + CLIP_ROW + 9, 1);
        assert_eq!(d.clip, "one");
        d.input(Input::Key(v));
        let q = Desk::forget_box(d.pop_rect().unwrap());
        click(&mut d, q.x + 5, q.y + 5, 1);
        assert!(d.clips.is_empty() && d.pop.is_none());
        // a password can be put in, and is kept nowhere
        d.set_secret_clip("hunter2".into());
        assert!(d.copied() == "hunter2" && d.clips.is_empty() && !clipboard_file().exists());
        // so many and no more; and nothing at all if nobody wants it
        (0..50).for_each(|i| d.set_clip(format!("n{}", i)));
        assert_eq!(d.clips.len(), CLIPS);
        d.input(Input::Key(v));
        key(&mut d, "end");
        d.compose();
        key(&mut d, "esc");
        d.change("clips", "0");
        d.set_clip("x".into());
        assert!(d.clips.is_empty() && d.clip == "x");
        d.settings.unset("clips");
    }

    #[test]
    fn a_part_of_the_screen() {
        let (mut d, _one) = desk(900, 700);
        d.open_native("mb:calc", None);
        let wants = |d: &mut Desk| std::mem::take(&mut d.wants).into_iter().find_map(|w| match w { Want::Look(s) => Some(s), _ => None });
        for (mods, what) in [(0, Shoot::All), (ALT, Shoot::Window), (SHIFT, Shoot::Part)] {
            d.input(Input::Key(Key { sym: Sym::Print, mods, repeat: false }));
            assert_eq!(wants(&mut d), Some(what));
        }
        // a screen with two pixels for each of the desktop's
        let mut real = Canvas::new(1800, 1400);
        for (i, p) in real.px.iter_mut().enumerate() {
            *p = (i % 1800) as u32 | ((i / 1800) as u32) << 12;
        }
        let shot = |d: &mut Desk| {
            assert!(until(d, |d| d.clip_png.is_some() && d.notes.iter().any(|n| n.title == "Screenshot")));
            d.notes.clear();
            let b = d.clip_png.take().unwrap();
            // (the file is the same as what the others get)
            assert!(matches!(&d.clips[0], Clip::Shot(p, small) if std::fs::read(p).unwrap() == *b && small.w <= 48 && small.h <= 28));
            let n = |i: usize| i32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
            (n(16), n(20))
        };
        let win = d.windows[0].rect;
        d.looked(Shoot::Window, real.clone());
        assert_eq!(shot(&mut d), (win.w * 2, win.h * 2));
        let part = cut_out(&real, Rect::new(602, 502, 200, 100));
        assert_eq!((part.w, part.h, part.px[0], part.px[200]), (200, 100, 602 | 502 << 12, 602 | 503 << 12));
        // dragged, from the lower right to the upper left
        d.looked(Shoot::Part, real.clone());
        d.compose();
        d.input(Input::Move(400, 300));
        d.input(Input::Button(1, true));
        d.input(Input::Move(301, 251));
        d.compose();
        d.input(Input::Button(1, false));
        assert!(d.frozen.is_none());
        assert_eq!(shot(&mut d), (200, 100));
        // a click on a window is that window, one beside it everything
        for (at, size) in [((win.x + 20, win.y + 60), (win.w * 2, win.h * 2)), ((890, 690), (1800, 1400))] {
            d.looked(Shoot::Part, real.clone());
            click(&mut d, at.0, at.1, 1);
            assert_eq!(shot(&mut d), size);
        }
        // not at all, and later
        d.looked(Shoot::Part, real.clone());
        key(&mut d, "esc");
        assert!(d.frozen.is_none() && d.clip_png.is_none());
        d.looked(Shoot::Part, real);
        let q = d.frozen_bar().1[1].0;
        click(&mut d, q.x + 3, q.y + 3, 1);
        assert!(d.frozen.is_none() && d.shoot_at.is_some());
        d.shoot_at = Some(Instant::now());
        d.tick();
        assert_eq!(wants(&mut d), Some(Shoot::All));
        // text that is copied afterwards counts again
        d.clip_png = Some(Rc::new(vec![1]));
        assert_eq!(d.copied(), "");
        d.set_clip("text".into());
        assert_eq!((d.copied(), d.copied_picture().is_none()), ("text", true));
    }

    /// Glass: off until somebody wants it, and a part that is drawn again looks
    /// as if all of it had been.
    #[test]
    fn glass_fits_together() {
        let (mut d, _one) = desk(900, 700);
        assert!(!d.glass.on);
        d.open_native("mb:files", None);
        d.open_native("mb:calc", None);
        d.note("Hello", "Something to read", 900);
        for w in &mut d.windows {
            w.rect = w.rect.shift(30, 20);
        }
        d.hurt_all();
        d.compose();
        let solid = d.canvas.px.clone();
        for how in ["bars", "all"] {
            d.change("glass", how);
            assert!(d.glass.on && d.glass.windows == (how == "all"));
            d.compose();
            assert!(d.canvas.px != solid);
            let all = d.canvas.px.clone();
            // (the clock may have gone on in the meantime: not where it is)
            for r in [Rect::new(300, 200, 9, 16), Rect::new(60, 300, 300, 40), Rect::new(780, 560, 60, 60), Rect::new(0, 100, 80, 200), Rect::new(420, 90, 200, 300)] {
                d.canvas.px[(r.y * 900 + r.x) as usize] = 0xff00ff;
                d.hurt(r);
                let done = d.compose();
                assert!(done.iter().any(|q| q.and(r) == r));
                let wrong = (0..all.len()).find(|i| all[*i] != d.canvas.px[*i]);
                assert!(wrong.is_none(), "{} {:?}: {:?}", how, r, wrong.map(|i| (i % 900, i / 900)));
            }
        }
        d.change("glass", "0");
        d.hurt_all();
        d.compose();
        // as before (the clock may have gone on: only a few letters of it may differ)
        let diff: Vec<(i32, i32)> = (0..solid.len()).filter(|i| solid[*i] != d.canvas.px[*i]).map(|i| (i as i32 % 900, i as i32 / 900)).collect();
        if let (Some(a), Some(b)) = (diff.iter().map(|p| p.0).min(), diff.iter().map(|p| p.0).max()) {
            let (t, u) = (diff.iter().map(|p| p.1).min().unwrap(), diff.iter().map(|p| p.1).max().unwrap());
            assert!(b - a < 60 && u - t < 20, "not as before: {}..{} x {}..{}", a, b, t, u);
        }
        // the look for those who need contrast stays solid
        d.change("glass", "all");
        d.change("look", "contrast");
        assert!(!d.glass.on);
        d.settings.unset("glass");
        d.settings.unset("look");
    }

    #[test]
    fn the_terminal_is_megabytes_own() {
        let (mut d, _one) = desk(1024, 768);
        let dir = home().join("Documents");
        let _ = std::fs::create_dir_all(&dir);
        d.start(&format!("Terminal:{}", dir.display()));
        let w = d.windows.last().unwrap();
        assert_eq!((w.app.as_str(), w.title.as_str()), ("mb:terminal", "Terminal"));
        for k in "pwd".chars() {
            key(&mut d, &k.to_string());
        }
        key(&mut d, "enter");
        assert!(until(&mut d, |d| d.dump().contains("/Documents")), "{}", d.dump());
        assert!(!d.dump().contains("Kilobyte") && !d.dump().contains("Program Manager"));
        // the one of the Programs menu is this one, too
        assert_eq!(crate::natives::instead("Terminal"), Some("mb:terminal"));
    }

    #[test]
    fn a_program_types_shows_and_ends() {
        let (mut d, _one) = desk(1024, 768);
        sh(&mut d, "read a; echo got $a; read b");
        for k in ["h", "i", "enter"] {
            key(&mut d, k);
        }
        assert!(until(&mut d, |d| d.dump().contains("got hi")), "{}", d.dump());
        key(&mut d, "enter");
        assert!(until(&mut d, |d| d.windows.is_empty()));
        assert_eq!(d.focus, None);
    }

    #[test]
    fn windows_move_dock_and_go_to_other_workspaces() {
        let (mut d, _one) = desk(1280, 800);
        let a = sh(&mut d, "sleep 9");
        let b = sh(&mut d, "sleep 9");
        assert_eq!(d.focus, Some(b));
        key(&mut d, "super+left");
        let r = d.win(b).unwrap().rect;
        assert_eq!((r.x, r.y, r.w, r.h), (RAIL, 0, (1280 - RAIL) / 2, 800));
        key(&mut d, "super+down");
        assert!(d.win(b).unwrap().rect != r);
        // drag it by its title to the top: maximised
        let r = d.win(b).unwrap().rect;
        d.input(Input::Move(r.x + 200, r.y + 10));
        d.input(Input::Button(1, true));
        d.input(Input::Move(r.x + 230, r.y + 60));
        assert_eq!(d.win(b).unwrap().rect.x, r.x + 30);
        d.input(Input::Move(600, 0));
        d.input(Input::Button(1, false));
        let work = d.work();
        assert_eq!(d.win(b).unwrap().rect, work);
        key(&mut d, "super+shift+2");
        assert_eq!((d.space, d.focus), (0, Some(a)));
        key(&mut d, "super+2");
        assert_eq!((d.space, d.focus), (1, Some(b)));
        key(&mut d, "super+q");
        assert_eq!(d.focus, None);
        d.compose();
    }

    #[test]
    fn alt_tab_goes_back_and_forth() {
        let (mut d, _one) = desk(1024, 768);
        let a = sh(&mut d, "sleep 9");
        let b = sh(&mut d, "sleep 9");
        key(&mut d, "alt+tab");
        d.compose();
        d.input(Input::Released(Sym::Alt));
        assert_eq!(d.focus, Some(a));
        key(&mut d, "alt+tab");
        d.input(Input::Released(Sym::Alt));
        assert_eq!(d.focus, Some(b));
    }

    #[test]
    fn the_programs_panel_finds_and_starts() {
        let (mut d, _one) = desk(1024, 768);
        key(&mut d, "super");
        d.input(Input::Released(Sym::Super));
        for k in ["m", "o", "n"] {
            key(&mut d, k);
        }
        d.compose();
        key(&mut d, "enter");
        assert_eq!(d.windows[0].app, "mb:monitor");
        // Super with another key does not open the panel
        key(&mut d, "super");
        key(&mut d, "super+m");
        d.input(Input::Released(Sym::Super));
        assert!(d.pop.is_none() && d.windows[0].minimised);
        // a click on its icon in the rail brings it back
        let r = d.rail().into_iter().find(|(_, h)| *h == Hit::App("mb:monitor".into())).unwrap().0;
        click(&mut d, r.x + 20, r.y + 20, 1);
        assert!(!d.windows[0].minimised);
        click(&mut d, r.x + 20, r.y + 20, 3);
        assert!(matches!(&d.pop, Some(Pop::Menu(m)) if m.items.len() == 4));
        key(&mut d, "up");
        key(&mut d, "enter");
        assert!(d.windows.is_empty());
    }

    #[test]
    fn everything_open_draws_on_every_screen() {
        for (w, h) in [(640, 400), (800, 600), (1920, 1080)] {
            let (mut d, _one) = desk(w, h);
            for a in natives::TABLE.lines().map(|l| l.split('|').next().unwrap()) {
                d.start(a);
                d.compose();
            }
            for p in [Hit::Programs, Hit::Status, Hit::Clock] {
                let r = d.rail().into_iter().find(|(_, q)| *q == p).unwrap().0;
                click(&mut d, r.x + 9, r.y + 9, 1);
                assert!(d.pop.is_some(), "{:?}", p);
                d.compose();
                click(&mut d, r.x + 9, r.y + 9, 1);
                assert!(d.pop.is_none(), "{:?}", p);
            }
            d.ask_power("reboot");
            d.compose();
            // what one part shows is what drawing it all at once shows
            key(&mut d, "esc");
            d.compose();
            let before = d.canvas.px.clone();
            d.hurt(Rect::new(w / 3, h / 3, 97, 55));
            d.hurt(Rect::new(0, h / 2, 60, 99));
            d.compose();
            assert!(d.canvas.px == before);
            d.resize(700, 500);
            d.compose();
        }
    }

    #[test]
    fn programs_ask_for_things() {
        let (mut d, _one) = desk(1024, 768);
        let path = d.sock_path.clone();
        let ask = |d: &mut Desk, line: &str| {
            let mut s = UnixStream::connect(&path).unwrap();
            writeln!(s, "{}", line).unwrap();
            d.tick();
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut t = String::new();
            let _ = s.read_to_string(&mut t);
            t.trim().to_string()
        };
        assert_eq!(ask(&mut d, r#"{"run": "window", "title": "Clock", "size": "S", "argv": ["sleep", "9"], "cwd": "/"}"#), "0");
        let id = d.windows[0].id;
        assert_eq!(d.windows[0].title, "Clock");
        assert_eq!(ask(&mut d, r#"{"run": "notify", "title": "Mail", "text": "You have mail"}"#), "0");
        assert_eq!(d.notes.len(), 1);
        assert_eq!(ask(&mut d, r#"{"run": "clip", "text": "copied"}"#), "0");
        assert_eq!(d.clip, "copied");
        assert!(ask(&mut d, &format!(r#"{{"run": "where", "win": {}}}"#, id)).starts_with(r#"{"ok": true, "x": 0"#));
        assert!(ask(&mut d, r#"{"run": "where", "win": 99}"#).contains("false"));
        assert_eq!(ask(&mut d, "nonsense"), "1");

        // pixels in a window
        let f = home().join("pixels");
        let mut b = vec![0u8; 64 + 40 * 30 * 4];
        for (i, v) in [u32::from_le_bytes(*b"MBPX"), 1, 10, 8, 30, 20, 40, 30].iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        for p in b[64..].chunks_exact_mut(4) {
            p.copy_from_slice(&[0x33, 0x22, 0x11, 0]);
        }
        std::fs::write(&f, &b).unwrap();
        assert_eq!(ask(&mut d, &format!(r#"{{"run": "pixels", "win": {}, "path": "{}", "pid": {}}}"#, id, f.display(), std::process::id())), "0");
        d.tick();
        d.compose();
        let i = d.windows[0].inside();
        assert_eq!(d.canvas.get(i.x + 10, i.y + 8), 0x112233);
        assert_ne!(d.canvas.get(i.x + 9, i.y + 8), 0x112233);
        assert_ne!(d.canvas.get(i.x + 40, i.y + 8), 0x112233);
        assert_eq!(ask(&mut d, &format!(r#"{{"run": "repaint", "win": {}, "end": true}}"#, id)), "0");
        d.compose();
        assert_ne!(d.canvas.get(i.x + 10, i.y + 8), 0x112233);
    }

    #[test]
    fn a_folder_on_the_desktop_opens() {
        let (mut d, _one) = desk(1024, 768);
        assert_eq!(d.icons.len(), 4);
        let r = d.icon_rect(3);
        click(&mut d, r.x + 20, r.y + 20, 1);
        click(&mut d, r.x + 20, r.y + 20, 1);
        assert_eq!(d.windows[0].title, "Folder");
        // a window can be made larger at its corner
        let r = d.windows[0].rect;
        d.input(Input::Move(r.right() - 1, r.bottom() - 1));
        assert_eq!(d.shape(), 3);
        d.input(Input::Button(1, true));
        d.input(Input::Move(r.right() + 40, r.bottom() + 25));
        d.input(Input::Button(1, false));
        assert_eq!((d.windows[0].rect.w, d.windows[0].rect.h), (r.w + 41, r.h + 26));
    }

    #[test]
    fn light_dark_and_full_resolution_are_one_click() {
        let (mut d, _one) = desk(1024, 768);
        let press = |d: &mut Desk, what: &str| {
            d.open_quick();
            let r = d.pop_rect().unwrap();
            let (q, _) = Desk::quick_toggles(r).into_iter().find(|b| b.1 == what).unwrap();
            assert!(text_width(what) < q.w - 6, "{}", what);
            click(d, q.x + 5, q.y + 5, 1);
            d.end_pop();
        };
        let was = crate::look::is_dark(&d.look);
        press(&mut d, "Dark");
        assert_ne!(crate::look::is_dark(&d.look), was);
        press(&mut d, "Dark");
        assert_eq!(crate::look::is_dark(&d.look), was);
        press(&mut d, "Full resolution");
        assert!(matches!(&d.fine_wall, Some(Some(_))) && d.settings.get("detail", "") == "fine");
        press(&mut d, "Do not disturb");
        assert!(d.set_on("quiet"));
        // the living valley is painted aside, and shown when it is ready
        d.change("wallpaper", "living");
        assert!(until(&mut d, |d| { d.slowly(); matches!(&d.fine_wall, Some(Some(c)) if c.w == 1024) }));
        // (one that comes too late, or in another size, is not shown)
        d.resize(800, 600);
        assert_eq!((d.wall.w, d.wall.h), (800, 600));
        d.fine_wall = Some(None);
        d.fine_valley(Canvas::new(1024, 768));
        assert!(matches!(d.fine_wall, Some(None)));
        d.change("wallpaper", "hills");
        d.fine_valley(Canvas::new(800, 600));
        press(&mut d, "Full resolution");
        assert!(matches!(d.fine_wall, Some(None)));
    }

    #[test]
    fn all_wallpapers_can_be_reached() {
        let (mut d, _one) = desk(1024, 768);
        d.start("Settings:Wallpaper");
        let r = d.windows[0].inside();
        d.compose();
        for _ in 0..80 {
            d.input(Input::Move(r.x + 300, r.y + 200));
            d.input(Input::Wheel(3));
        }
        d.compose();
        // the last one, in the lowest row
        let n = crate::look::WALLPAPERS.len() as i32 - 1;
        click(&mut d, r.x + 16 + n % 6 * 102 + 40, r.y + 370, 1);
        d.tick();
        assert_eq!(d.settings.get("wallpaper", ""), crate::look::WALLPAPERS[n as usize].0);
    }

    #[test]
    fn sticks_and_discs_come_and_go() {
        let (mut d, _one) = desk(1024, 768);
        let dir = home().join("stick");
        std::fs::create_dir_all(&dir).unwrap();
        let there = |kind: &str, dev: &str, name: &str, folder: &Path| Drive { kind: kind.into(), dev: dev.into(), name: name.into(), bytes: 9, folder: folder.display().to_string() };
        let (old, stick) = (there("stick", "/dev/sda1", "OLD", Path::new("")), there("stick", "/dev/sdb1", "HOLIDAY", Path::new("")));
        // what is there at the start is only shown
        d.new_drives("1".into(), vec![old.clone()]);
        d.read_desktop();
        assert!(d.notes.is_empty() && d.icons.iter().any(|k| k.name == "OLD" && k.kind == "drive"));
        // one that comes later is asked about, if somebody wants that
        d.settings.set("plug", "ask");
        d.new_drives("2".into(), vec![old.clone(), stick.clone()]);
        assert!(matches!(&d.notes.last().unwrap().act, Some((_, Do::Start(s))) if s == "Drive:open:/dev/sdb1"));
        // (nothing opens behind the lock screen)
        d.settings.set("plug", "open");
        d.notes.clear();
        d.lock(None);
        d.new_drives("3".into(), vec![old.clone()]);
        d.new_drives("4".into(), vec![old.clone(), stick.clone()]);
        assert!(d.windows.is_empty() && d.notes.last().is_some_and(|n| n.act.is_some()));
        d.lock = None;
        // open: a window, and how to get it out again
        d.notes.clear();
        d.drive_opened(stick.clone(), Ok(("stick".into(), dir.display().to_string())));
        assert_eq!(d.windows.last().map(|w| w.title.as_str()), Some("stick"));
        assert!(matches!(&d.notes.last().unwrap().act, Some((_, Do::Start(s))) if s == "Drive:eject:/dev/sdb1"));
        let open = Drive { folder: dir.display().to_string(), ..stick.clone() };
        d.new_drives("5".into(), vec![old.clone(), open.clone()]);
        // pulled out while open: the window goes elsewhere, and somebody says so
        d.notes.clear();
        d.new_drives("6".into(), vec![old.clone()]);
        d.tick();
        assert!(d.notes.iter().any(|n| n.lines.join(" ").contains("Take out")));
        assert!(d.windows.iter().all(|w| w.title != "stick"));
        // taken out as it should be: only that it can go now
        d.new_drives("7".into(), vec![old.clone(), open.clone()]);
        d.let_go_of.push("/dev/sdb".into());
        d.notes.clear();
        d.drive_ejected(open.clone(), Ok(()));
        d.new_drives("8".into(), vec![old.clone()]);
        assert_eq!(d.notes.len(), 1);
        assert!(d.notes[0].lines[0].contains("unplug") && d.let_go_of.is_empty());
        d.drive_ejected(open, Err("Still used by soffice.".into()));
        assert!(d.notes[0].lines.join(" ").contains("soffice"));
        // a CD plays, but not if nobody wants it
        d.windows.clear();
        d.settings.set("disc", "nothing");
        let cd = there("audio", "/dev/sr0", "Audio CD", Path::new(""));
        d.new_drives("9".into(), vec![cd.clone()]);
        assert!(d.windows.is_empty());
        d.settings.set("disc", "play");
        d.new_drives("10".into(), vec![]);
        d.new_drives("11".into(), vec![cd]);
        assert_eq!(d.windows.last().map(|w| w.app.as_str()), Some("mb:music"));
        d.new_drives("12".into(), vec![]);
        assert!(d.windows.is_empty());
        drives::set(vec![]);
    }

    #[test]
    fn windows_of_x_programs_are_like_all_others() {
        let (mut d, _one) = desk(1024, 768);
        d.on_x = true;
        let info = |id, owner| Info { id, owner, title: format!("Number {}", id), class: "Thing".into(), size: (400, 300), ..Info::default() };
        d.x_new(info(7, 0));
        d.x_new(info(7, 0));
        assert_eq!((d.windows.len(), d.windows[0].title.as_str(), d.windows[0].app.as_str()), (1, "Number 7", "Apt:thing"));
        let area = |p: &Plan, id: Id| p.spots.iter().find(|s| s.id == id).map_or(0, |s| s.seen.iter().map(|r| r.w * r.h).sum::<i32>());
        let p = d.x_plan();
        assert_eq!((p.focus, p.spots[0].at.w, p.spots[0].at.h), (Some(7), 400, 300));
        let whole = area(&p, 7);
        assert!((119_900..=120_000).contains(&whole), "{}", whole);
        // a dialog lies in the middle of its window, and covers a part of it
        d.x_new(Info { size: (100, 60), ..info(8, 7) });
        let (a, b) = (d.windows[0].rect, d.windows[1].rect);
        assert!((a.x + a.w / 2 - b.x - b.w / 2).abs() < 2 && (a.y + a.h / 2 - b.y - b.h / 2).abs() < 2);
        let p = d.x_plan();
        assert!(p.focus == Some(8) && area(&p, 7) < whole - 6000 && area(&p, 8) > 5900);
        // the desktop's menus are above all, and have the keyboard
        d.toggle_launcher();
        let r = d.pop_rect().unwrap();
        let p = d.x_plan();
        assert_eq!(p.focus, None);
        assert!(p.spots.iter().all(|s| s.seen.iter().all(|q| !q.shift(s.at.x, s.at.y).hits(r))));
        d.x_front(7);
        assert!(d.pop.is_none() && d.x_plan().focus == Some(7));
        // as large as the screen, with its own dialog above it, but not with a stranger
        d.x_full(7, true);
        d.x_front(8);
        assert!(d.x_plan().spots.iter().any(|s| s.id == 7 && s.full && s.at == d.all()));
        d.x_new(info(9, 0));
        assert!(!d.x_plan().spots.iter().any(|s| s.full));
        // one with a title bar of its own has no second one
        d.x_new(Info { bare: true, ..info(10, 0) });
        let w = d.windows.iter().find(|w| w.title == "Number 10").unwrap();
        assert_eq!((w.rect.w, w.rect.h, w.inside().h), (402, 302, 300));
        d.x_gone(10);
        // put away, or locked: nothing can be seen
        d.x_small(9);
        assert_eq!(area(&d.x_plan(), 9), 0);
        d.lock(None);
        let p = d.x_plan();
        assert!(p.focus.is_none() && p.spots.iter().all(|s| s.seen.is_empty()));
        d.lock = None;
        // it is asked to close, and goes when its program lets it
        d.x_front(8);
        key(&mut d, "alt+f4");
        assert_eq!(d.x_plan().tells, [crate::guest::Tell::Close(8)]);
        assert_eq!(d.windows.len(), 3);
        d.x_gone(8);
        d.x_change(7, |i| i.title = "Another".into());
        assert!(d.windows.len() == 2 && d.windows.iter().any(|w| w.title == "Another"));
        // (nobody there by that name)
        d.x_gone(1234);
        d.x_size(1234, 5, 5);
        d.x_size(7, 5000, 10);
        assert!(d.windows.iter().all(|w| w.rect.w <= 1024));
        d.compose();
    }

    #[test]
    fn programs_and_files_have_shortcuts_on_the_desktop() {
        let (mut d, _one) = desk(1024, 768);
        let n = d.icons.len();
        d.act(Do::Shortcut("mb:calc".into()));
        d.act(Do::Shortcut("mb:calc".into()));
        d.icons_seen = None;
        d.read_desktop();
        // (once is enough)
        assert_eq!(d.icons.len(), n + 1);
        let i = d.icons.iter().position(|k| k.app == "mb:calc").unwrap();
        assert!(!d.icons[i].name.contains("desktop"), "{}", d.icons[i].name);
        let r = d.icon_rect(i);
        click(&mut d, r.x + 20, r.y + 20, 1);
        click(&mut d, r.x + 20, r.y + 20, 1);
        assert_eq!(d.windows.last().map(|w| w.app.as_str()), Some("mb:calc"));
        click(&mut d, r.x + 20, r.y + 20, 3);
        assert!(matches!(&d.pop, Some(Pop::Menu(m)) if m.items.iter().any(|t| t.0 == "Take off the desktop")));
        std::fs::remove_file(&d.icons[i].path).unwrap();
        // a file that lies elsewhere
        let to = home().join("Desktop/There");
        std::os::unix::fs::symlink("/usr", &to).unwrap();
        d.icons_seen = None;
        d.read_desktop();
        let k = d.icons.iter().find(|k| k.name == "There").unwrap();
        assert!(k.link && k.dir);
        std::fs::remove_file(to).unwrap();
        assert_eq!(natives::free_name(Path::new("/"), "usr"), Some(PathBuf::from("/usr 2")));
    }

    #[test]
    fn the_first_page_of_programs_and_the_search() {
        let (mut d, _one) = desk(1280, 800);
        d.toggle_launcher();
        let l = |q: &str, cat: usize| Launcher { cat, query: q.into(), sel: 0, top: 0 };
        let names = |d: &Desk, q: &str| d.found(&l(q, 0)).iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        assert!(d.found(&l("", 0)).len() >= 12);
        d.extra = vec![App { id: "Settings:Wi-Fi".into(), cat: "setting".into(), name: "Wi-Fi".into(), help: "Connect".into(), sign: String::new(), size: "M".into() }];
        assert_eq!(names(&d, "wifi")[..2], ["Wi-Fi", "Settings"]);
        assert_eq!(names(&d, "internet")[0], "Browser");
        assert!(names(&d, "print").contains(&"Print something".to_string()));
        assert_eq!((worked_out("12*7"), worked_out("7"), worked_out("a-b"), worked_out("2+")), (Some("84".into()), None, None, None));
        // an answer opens Help at that place
        d.start("Help:2");
        assert!(d.dump().starts_with("Connect to Wi-Fi"), "{}", d.dump());
        d.start("Help:3");
        assert!(d.windows.len() == 1 && d.dump().starts_with("Write a letter"));
        // without Start here: Programs begins with all of them, and Start here is not in the list
        d.end_pop();
        d.change("start_here", "0");
        d.toggle_launcher();
        assert!(matches!(&d.pop, Some(Pop::Launcher(l)) if l.cat == 1));
        assert!(!d.shown_cats().contains(&0));
        d.compose();
        let r = d.pop_rect().unwrap();
        click(&mut d, r.x + 20, r.y + 46 + 30 + 10, 1);
        assert!(matches!(&d.pop, Some(Pop::Launcher(l)) if CATEGORIES[l.cat].0 == "recent"), "(the second line is Recent files now)");
        key(&mut d, "tab");
        assert!(matches!(&d.pop, Some(Pop::Launcher(l)) if CATEGORIES[l.cat].0 == "main"));
        key(&mut d, "shift+tab");
        key(&mut d, "shift+tab");
        key(&mut d, "shift+tab");
        assert!(matches!(&d.pop, Some(Pop::Launcher(l)) if CATEGORIES[l.cat].0 == "system"), "(round, past where Start here was)");
    }

    #[test]
    fn savers_notes_and_the_cat() {
        let (mut d, _one) = desk(1280, 800);
        d.start("Saver");
        assert!(d.saver.is_some());
        d.compose();
        d.input(Input::Move(d.pointer.0 + 3, d.pointer.1));
        assert!(d.saver.is_some());
        key(&mut d, "a");
        assert!(d.saver.is_none() && d.pop.is_none());
        // a note's button does what it says, the rest of the note puts it away
        d.note_with("Title", "text", 9, Some(("Open".into(), Do::Start("mb:calc".into()))));
        d.compose();
        let r = d.note_rects()[0];
        click(&mut d, r.x + 30, r.bottom() - 20, 1);
        assert!(d.notes.is_empty() && d.windows[0].app == "mb:calc");
        // (the right button only puts it away)
        d.note_with("Title", "text", 9, Some(("Open".into(), Do::Start("mb:sound".into()))));
        d.compose();
        let r = d.note_rects()[0];
        click(&mut d, r.x + 30, r.bottom() - 20, 3);
        assert!(d.notes.is_empty() && d.windows.len() == 1);
        d.act(Do::Close(d.windows[0].id));
        d.change("cat", "1");
        d.tick();
        let q = d.pets[0].place();
        click(&mut d, q.x + 10, q.y + 10, 1);
        d.compose();
        click(&mut d, q.x + 10, q.y + 10, 3);
        key(&mut d, "up");
        key(&mut d, "enter");
        assert!(d.pets.is_empty());
        d.change("pet_friends", "2");
        d.change("cat", "1");
        assert_eq!(d.pets.len(), 3);
        // up onto a window, wherever the dock is; the window can still be used
        for side in ["left", "top", "right", "bottom"] {
            d.change("dock", side);
            d.start("mb:calc");
            let id = d.windows[0].id;
            d.windows[0].place(Rect::new(500, 300, 300, 300));
            for _ in 0..200 {
                d.tick();
                d.compose();
                (0..3).for_each(|i| if i % 2 == 0 { d.pets[i].act("climb") } else { d.pets[i].act("talk") });
            }
            assert!(d.world().dock.is_some_and(|k| d.rail_box().or(k) == d.rail_box() && !d.rail().iter().any(|(r, _)| r.hits(k))), "{}", side);
            click(&mut d, 500 + 300 - 6 - 14, 300 + 14, 1);
            assert!(d.index(id).is_none());
        }
        d.change("night", "1");
        assert!(d.warm == 2 && d.wants.contains(&Want::Warm(2)));
    }

    #[test]
    fn snow_lies_down_and_animals_leave_their_prints() {
        let (mut d, _one) = desk(1280, 800);
        d.change("living_sky", "snow");
        d.change("wallpaper", "living");
        assert!(d.valley.as_ref().is_some_and(|v| v.falling.is_some() && v.air.white == 1.0));
        d.start("mb:calc");
        d.windows[0].place(Rect::new(400, 300, 300, 300));
        d.change("cat", "1");
        let id = d.windows[0].id;
        let end = Instant::now() + Duration::from_millis(500);
        while Instant::now() < end {
            d.tick();
            d.compose();
        }
        // half a minute later
        let v = d.valley.as_mut().unwrap();
        v.next = Instant::now();
        if let Some(t) = Instant::now().checked_sub(Duration::from_secs(100)) {
            v.snow.get_mut(&id).unwrap().since = t;
            d.tick();
            d.compose();
            assert_eq!(d.snow_on(id), 7);
            assert!(crate::gfx::luma(d.canvas.get(550, 297) & 0xffffff) > 200);
            // shaken off
            d.windows[0].place(Rect::new(420, 300, 300, 300));
            d.valley.as_mut().unwrap().next = Instant::now();
            d.tick();
            assert_eq!(d.snow_on(id), 0);
        }
        d.change("living_sky", "sun");
        assert!(d.valley.as_ref().is_some_and(|v| v.falling.is_none()));
        d.change("wallpaper", "hills");
        assert!(d.valley.is_none());
        d.compose();
    }

    #[test]
    fn guests_come_bring_something_and_go() {
        let (mut d, _one) = desk(1280, 800);
        let t = crate::visit::Traveller { kind: "duck".into(), coat: 1, name: "Quax".into(), size: 4 };
        let g = pets::Guest { visit: "v".into(), from: "x".into(), who: "Ann".into(), file: None, until: Instant::now() + Duration::from_secs(99), strokes: 0, treats: 0 };
        d.pets.push(Pet::guest(&t, &d.settings, g).unwrap());
        d.pets[0].tell("Hello!");
        let end = Instant::now() + Duration::from_millis(400);
        while Instant::now() < end { d.tick(); d.compose(); }
        let q = d.pets[0].place();
        click(&mut d, q.x + q.w / 2, q.y + q.h / 2, 1);
        assert_eq!(d.pets[0].guest.as_ref().unwrap().strokes, 1);
        // one's own animals may change, the guest stays
        d.change("cat", "1");
        assert_eq!(d.pets.len(), 2);
        d.change("cat", "0");
        assert_eq!(d.pets.len(), 1);
        d.act(Do::Pet(0, "home"));
        let end = Instant::now() + Duration::from_secs(12);
        while !d.pets.is_empty() && Instant::now() < end { d.tick(); d.compose(); std::thread::sleep(Duration::from_millis(5)); }
        assert!(d.pets.is_empty());
    }

    #[test]
    fn one_can_look_inside() {
        let (mut d, _one) = desk(1280, 800);
        d.start("mb:calc");
        d.open_term("Terminal", "Terminal", "M", &["sleep".into(), "20".into()], None);
        let key_i = Key { sym: Sym::Char('i'), mods: SUPER, repeat: false };
        d.input(Input::Key(key_i));
        let id = d.focus.unwrap();
        let n = d.inside.as_ref().unwrap().all[&id].clone();
        assert!(n.command.contains("sleep") && d.inside.as_ref().unwrap().desk.is_some(), "{:?}", n);
        d.compose();
        std::thread::sleep(Duration::from_millis(950));
        d.tick();
        d.compose();
        key(&mut d, "a");
        assert!(d.inside.is_none());
        // held down: gone when it is let go
        d.input(Input::Key(key_i));
        d.input(Input::Released(Sym::Char('i')));
        assert!(d.inside.is_some());
        d.input(Input::Key(Key { repeat: true, ..key_i }));
        d.input(Input::Released(Sym::Char('i')));
        assert!(d.inside.is_none());
    }

    #[test]
    fn icons_can_be_dropped_on_folders() {
        let (mut d, _one) = desk(1280, 800);
        std::fs::write(home().join("Desktop/z.txt"), "x").unwrap();
        d.icons_seen = None;
        d.read_desktop();
        let at = |d: &Desk, n: &str| d.icons.iter().position(|i| i.name == n).map(|i| d.icon_rect(i)).unwrap();
        let (a, b) = (at(&d, "z.txt"), at(&d, "Folder"));
        d.input(Input::Move(a.x + 30, a.y + 20));
        d.input(Input::Button(1, true));
        d.input(Input::Move(b.x + 40, b.y + 30));
        d.compose();
        d.input(Input::Button(1, false));
        assert!(home().join("Desktop/Folder/z.txt").exists());
    }

    #[test]
    fn a_wallpaper_in_every_pixel_of_the_screen() {
        let (mut d, _one) = desk(320, 200);
        d.set_scale(2);
        d.change("detail", "fine");
        let f = d.fine_wall.take().flatten().unwrap();
        assert_eq!((f.w, f.h), (640, 400));
        assert!(d.wall.px.iter().all(|p| p & WALL != 0));
        d.change("detail", "pixels");
        assert!(matches!(d.fine_wall.take(), Some(None)));
    }

    /// Somebody who clicks and types without looking: nothing may break.
    /// (One test for each size of screen, so that they can run side by side.)
    fn anything(round: u64, w: i32, h: i32) {
        let (mut d, _one) = desk(w, h);
        let ids: Vec<&str> = natives::TABLE.lines().map(|l| l.split('|').next().unwrap()).filter(|i| !matches!(*i, "mb:browser" | "mb:recorder" | "mb:shop")).collect();
        let pages: Vec<String> = tune::TABS.iter().map(|t| format!("Settings:{}", t.id)).chain(["Looks", "Wallpaper", "Screen", "Saver", "Pet", "Face"].map(|p| format!("Settings:{}", p))).collect();
        let keys = ["a", "n", "1", "5", "space", "enter", "esc", "tab", "up", "down", "left", "right", "backspace", "delete", "pageup", "pagedown", "home", "end", "f1", "f2", "ctrl+a", "ctrl+z", "ctrl+c", "ctrl+v", "super+left", "super+up", "super+down", "super+d", "alt+tab", "super+2", "super+1", "ctrl+s", "ü"];
        let mut dice = crate::games::Dice::with(round * 977 + 5);
        for i in 0..ids.len() + pages.len() {
            if let Some(id) = ids.get(i) { d.start(id) } else { d.start(&pages[i - ids.len()]) }
            d.tick();
            d.compose();
            for _ in 0..45 {
                // mostly in the window in front
                let r = d.focused().map_or(Rect::new(0, 0, w, h), |w| w.rect);
                let r = if dice.roll(8) == 0 { Rect::new(0, 0, w, h) } else { r };
                let (x, y) = ((r.x + dice.roll(r.w.max(1) as usize) as i32).clamp(0, w - 1), (r.y + dice.roll(r.h.max(1) as usize) as i32).clamp(0, h - 1));
                match dice.roll(9) {
                    0..=3 => click(&mut d, x, y, 1),
                    4 => click(&mut d, x, y, 3),
                    5 => {
                        click(&mut d, x, y, 1);
                        click(&mut d, x, y, 1);
                    }
                    6 => {
                        d.input(Input::Move(x, y));
                        d.input(Input::Button(1, true));
                        d.input(Input::Move((x + 90).min(w - 1), (y + 40).min(h - 1)));
                        d.input(Input::Button(1, false));
                    }
                    7 => d.input(Input::Wheel(dice.roll(9) as i32 - 4)),
                    _ => {
                        let k = keys[dice.roll(keys.len())];
                        key(&mut d, k);
                        d.input(Input::Released(Sym::Alt));
                    }
                }
                // (a question to turn the computer off is answered with no)
                if matches!(d.pop, Some(Pop::Question(_))) {
                    key(&mut d, "esc");
                }
                if d.lock.is_some() {
                    d.lock = None;
                }
                if d.saver.is_some() {
                    key(&mut d, "esc");
                }
                if dice.roll(4) == 0 {
                    d.tick();
                    d.compose();
                }
            }
            d.wants.clear();
            if d.windows.len() > 5 {
                for id in d.windows.iter().map(|w| w.id).collect::<Vec<_>>() {
                    d.close(id);
                }
            }
        }
    }

    #[test]
    fn anything_can_be_clicked_and_typed_medium() {
        anything(0, 1280, 800);
    }

    #[test]
    fn anything_can_be_clicked_and_typed_small() {
        anything(1, 800, 600);
    }

    #[test]
    fn anything_can_be_clicked_and_typed_tiny() {
        anything(2, 640, 400);
    }

    #[test]
    fn anything_can_be_clicked_and_typed_large() {
        anything(3, 1920, 1080);
    }

    #[test]
    fn text_can_be_marked_and_pasted() {
        let (mut d, _one) = desk(1024, 768);
        let id = sh(&mut d, "printf 'some words here\\n'; cat");
        assert!(until(&mut d, |d| d.dump().contains("here")));
        let i = d.win(id).unwrap().inside();
        d.input(Input::Move(i.x + 5 * CELL_W + 2, i.y + 4));
        d.input(Input::Button(1, true));
        d.input(Input::Move(i.x + 9 * CELL_W + 2, i.y + 4));
        d.input(Input::Button(1, false));
        assert_eq!(d.clip, "words");
        key(&mut d, "ctrl+shift+v");
        key(&mut d, "enter");
        assert!(until(&mut d, |d| d.dump().matches("words").count() == 3), "{}", d.dump());
    }

    #[test]
    fn the_calendar_knows_its_days() {
        assert_eq!(first_weekday(2026, 11), 1); // 1 December 2026 is a Tuesday
        assert_eq!(first_weekday(2024, 1), 3); // 1 February 2024 is a Thursday
        assert_eq!((month_days(2024, 1), month_days(2100, 1), month_days(2026, 11)), (29, 28, 31));
    }

    #[test]
    fn the_pointer_leaves_no_trace() {
        let (mut d, _one) = desk(800, 600);
        // (not across a full minute: the clock in the dock would move on)
        while sys::now().sec > 55 {
            std::thread::sleep(Duration::from_millis(300));
        }
        d.hurt_all();
        d.compose();
        let clean = d.canvas.px.clone();
        let mut screen = Canvas::new(800, 600);
        for (x, y) in [(400, 300), (799, 599), (1, 1), (500, 20)] {
            d.input(Input::Move(x, y));
            d.render(|c, r| {
                for yy in r.y..r.bottom() {
                    for xx in r.x..r.right() {
                        screen.put(xx, yy, c.get(xx, yy));
                    }
                }
            });
            assert!(screen.get(x, y) == 0x0f0d1c);
        }
        d.hurt_all();
        d.input(Input::Move(400, 300));
        d.render(|_, _| {});
        assert!(d.canvas.px == clean);
    }
}
