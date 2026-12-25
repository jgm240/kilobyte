// (Part of desk.rs.) The modern style of the desktop: a flat taskbar with a
// search box, a start menu with a list and tiles, an overview of the windows
// and the desktops, and a panel at the side with messages and switches.
// What is not here is the same in both styles.

use crate::look::bar_colours;
use crate::vector::Img;

const BAR: i32 = 40;
/// A taskbar at the left or right.
const BAR_UP: i32 = 48;
const LINE: i32 = 36;
const FOUND_LINE: i32 = 44;
/// A small square of the tiles, with the gap after it.
const UNIT: i32 = 52;
const LIST_W: i32 = 256;
/// The tiles at first: groups parted by "/", wide ones with ":w".
const TILES: &str = "Everyday mb:browser:w mb:mail mb:edit mb:sheet mb:files mb:calendar:w mb:calc / Pictures_and_music mb:view mb:music Video / Discover mb:shop:w mb:weather";

/// A place in the start menu.
#[derive(Clone, Debug, PartialEq)]
enum Spot {
    /// A program of the list or a thing found: its number there.
    Row(usize),
    Head(String),
    Group(String),
    Tile(String),
    Side(&'static str),
    /// A button beside what was found.
    Open,
    Pin,
    Tiled,
}

/// A place in the overview.
#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Win(u32),
    Close(u32),
    Space(usize),
}

impl Desk {
    /// How thick the bar at the edge is.
    fn thick(&self) -> i32 {
        match (modern(), self.upright()) {
            (true, true) => BAR_UP,
            (true, false) => BAR,
            _ => RAIL,
        }
    }

    /// The box over the windows that starts at the edge of the taskbar, next to `at`.
    fn flush(&self, at: Rect, w: i32, h: i32, end: bool) -> Rect {
        let a = self.work();
        let (w, h) = (w.min(a.w), h.min(a.h));
        let x = if end { a.right() - w } else { at.x.min(a.right() - w).max(a.x) };
        let y = if end { a.bottom() - h } else { at.y.min(a.bottom() - h).max(a.y) };
        match self.side {
            Side::Bottom => Rect::new(x, a.bottom() - h, w, h),
            Side::Top => Rect::new(x, a.y, w, h),
            Side::Left => Rect::new(a.x, y, w, h),
            Side::Right => Rect::new(a.right() - w, y, w, h),
        }
    }

    // --- the taskbar ---------------------------------------------------------------------
    fn search_wide(&self) -> bool {
        !self.upright() && self.size.0 >= 1100 && self.set_on("search_box")
    }

    /// Every program in the taskbar needs this much of it.
    fn m_room(&self) -> (i32, i32) {
        let start = if self.search_wide() { 48 + 260 + 48 } else if self.upright() { 48 + 2 * 44 } else { 3 * 48 };
        (start, if self.upright() { 34 + 46 + 44 + 6 } else { 58 + 76 + 46 + 6 })
    }

    fn m_rail(&self) -> Vec<(Rect, Hit)> {
        let b = self.rail_box();
        let up = self.upright();
        // from the start
        let mut at = 0;
        let mut v = vec![];
        let mut take = |n: i32, hit: Hit| {
            v.push((if up { Rect::new(b.x, at, b.w, n) } else { Rect::new(at, b.y, n, b.h) }, hit));
            at += n;
        };
        let one = if up { 44 } else { 48 };
        take(48, Hit::Programs);
        take(if self.search_wide() { 260 } else { one }, Hit::Search);
        take(one, Hit::Tasks);
        for a in self.rail_apps() {
            take(one, Hit::App(a));
        }
        // from the end
        let mut to = if up { b.h } else { b.w };
        let mut back = |n: i32, hit: Hit| {
            to -= n;
            v.push((if up { Rect::new(b.x, to, b.w, n) } else { Rect::new(to, b.y, n, b.h) }, hit));
        };
        back(6, Hit::Desktop);
        back(if up { 44 } else { 46 }, Hit::Messages);
        back(if up { 46 } else { 76 }, Hit::Clock);
        back(if up { 34 } else { 58 }, Hit::Status);
        v
    }

    fn m_draw_rail(&self, c: &mut Canvas, l: &Look) {
        let b = self.rail_box();
        let [ground, ink, dim, lit] = bar_colours(l);
        c.fill(b, ground);
        let up = self.upright();
        let front = self.windows.iter().find(|w| Some(w.id) == self.focus).map(|w| w.app.clone());
        let mark = if luma(l.accent) < 110 { mix(l.accent, 0xffffff, 90) } else { l.accent };
        // (what draws with a look, on this ground)
        let on_bar = Look { panel: ground, well: ground, text: ink, dim, accent: mark, ..*l };
        for (r, hit) in self.m_rail() {
            let over = self.hover_rail.as_ref() == Some(&hit);
            let open = matches!((&self.pop, &hit), (Some(Pop::Launcher(_)), Hit::Programs) | (Some(Pop::Quick), Hit::Messages) | (Some(Pop::Calendar(_)), Hit::Clock) | (Some(Pop::Overview(_)), Hit::Tasks));
            if (over || open) && hit != Hit::Search {
                c.fill(r, if open { mix(ground, 0xffffff, 52) } else { lit });
            }
            let mid = (r.x + r.w / 2, r.y + r.h / 2);
            match hit {
                Hit::Programs => icons::logo(c, mid.0 - 10, mid.1 - 9, 3, if over || open { [mark, 0xffffff] } else { [ink, ink] }),
                Hit::Search => {
                    let wide = self.search_wide();
                    if wide {
                        let active = matches!(self.pop, Some(Pop::Launcher(_)));
                        let q = Rect::new(r.x, r.y, r.w, r.h);
                        let paper = if active { 0xffffff } else { mix(ground, 0xffffff, if over { 54 } else { 38 }) };
                        c.fill(q, paper);
                        if active {
                            c.frame(q, 1, mark);
                        }
                        let ink = if active { 0x1a1c20 } else { ink };
                        lens(c, r.x + 14, r.y + 13, ink);
                        let typed = match &self.pop { Some(Pop::Launcher(p)) => p.query.as_str(), _ => "" };
                        if typed.is_empty() {
                            c.text_fit(r.x + 38, r.y + 12, r.w - 46, "Search programs, files, help", if active { 0x646a74 } else { dim });
                        } else {
                            let old = c.push_clip(q.inset(2));
                            let w = text_width(typed);
                            let x = c.text(r.x + 38 - (w - r.w + 52).max(0), r.y + 12, typed, ink);
                            c.fill(Rect::new(x + 1, r.y + 12, 1, 16), ink);
                            c.set_clip(old);
                        }
                    } else {
                        if over {
                            c.fill(r, lit);
                        }
                        lens(c, mid.0 - 7, mid.1 - 7, ink);
                    }
                }
                Hit::Tasks => {
                    let (x, y) = (mid.0 - 8, mid.1 - 6);
                    c.frame(Rect::new(x, y, 11, 9), 1, ink);
                    c.fill(Rect::new(x, y + 11, 11, 2), ink);
                    c.fill(Rect::new(x + 14, y, 2, 9), ink);
                    c.fill(Rect::new(x + 14, y + 11, 2, 2), ink);
                }
                Hit::App(a) => {
                    let runs = self.windows.iter().filter(|w| w.app == a).count() as i32;
                    let is = front.as_ref() == Some(&a);
                    if is && !over {
                        c.fill(r, mix(ground, 0xffffff, 28));
                    }
                    self.app_icon(c, mid.0 - 12, mid.1 - 12, 24, &a);
                    if runs > 0 {
                        let far = if is || over { 0 } else { 5 };
                        let q = match self.side {
                            Side::Bottom => Rect::new(r.x + far, r.bottom() - 2, r.w - 2 * far, 2),
                            Side::Top => Rect::new(r.x + far, r.y, r.w - 2 * far, 2),
                            Side::Left => Rect::new(r.x, r.y + far, 2, r.h - 2 * far),
                            Side::Right => Rect::new(r.right() - 2, r.y + far, 2, r.h - 2 * far),
                        };
                        c.fill(q, mark);
                        if runs > 1 {
                            // (a second window looks out behind the first)
                            c.fill(if up { Rect::new(q.x, q.bottom() - 6, q.w, 1) } else { Rect::new(q.right() - 6, q.y, 1, q.h) }, ground);
                        }
                    }
                }
                Hit::Status => self.draw_status(c, mid.0 - 21, mid.1 - 5, &on_bar),
                Hit::Clock => {
                    let t = sys::now();
                    let time = clock_text(&t, self.set_on("seconds") && !up);
                    let date = if up { format!("{}.{}.", t.day, t.month + 1) } else { format!("{} {}", t.day, &MONTHS[t.month.clamp(0, 11) as usize][..3]) };
                    c.text_center(Rect::new(r.x, mid.1 - 17, r.w, 16), &time, ink);
                    c.text_center(Rect::new(r.x, mid.1 + 1, r.w, 16), &date, dim);
                }
                Hit::Messages => {
                    // a sheet with a corner folded: filled when there is something new
                    let q = Rect::new(mid.0 - 7, mid.1 - 7, 14, 12);
                    if self.news > 0 { c.fill(q, ink) } else { c.frame(q, 1, ink) }
                    c.fill(Rect::new(q.right() - 6, q.bottom(), 3, 1), ink);
                    c.fill(Rect::new(q.right() - 5, q.bottom() + 1, 2, 1), ink);
                    let line = if self.news > 0 { ground } else { ink };
                    (0..3).for_each(|i| c.fill(Rect::new(q.x + 3, q.y + 3 + i * 3, 8 - i / 2 * 3, 1), line));
                }
                Hit::Desktop => c.fill(if up { Rect::new(r.x, r.y, r.w, 1) } else { Rect::new(r.x, r.y, 1, r.h) }, mix(ground, 0xffffff, 60)),
                Hit::Space(_) => {}
            }
        }
    }

    /// A program's picture: what its window brings, or the one of the menu.
    fn app_icon(&self, c: &mut Canvas, x: i32, y: i32, n: i32, a: &str) {
        let win = self.windows.iter().find(|w| w.app == a);
        let own = win.and_then(|w| match &w.body {
            Body::Native(b) => b.icon(n),
            Body::Term(t) => t.over.as_ref().and_then(|o| o.native.icon(n)),
        });
        if let Some(i) = own {
            return i.draw(c, x, y);
        }
        let (sign, cat) = self.app(a).map(|k| (k.sign.clone(), k.cat.clone())).or_else(|| win.map(|w| (w.sign.clone(), w.cat.clone()))).unwrap_or_else(|| (a.chars().take(2).collect(), "more".into()));
        icons::sized(c, x, y, n, a, &sign, &cat);
    }

    // --- the start menu ----------------------------------------------------------------------------
    fn m_start_rect(&self) -> Rect {
        // (the same size while one searches: nothing jumps)
        let (w, h) = (48 + LIST_W + 20 + 6 * UNIT + 16, 640);
        self.flush(self.rail_place(&Hit::Programs), w, h, false)
    }

    /// The tiles as they are now: the name of the group, and (program, wide).
    fn tiles_now(&self) -> Vec<(String, Vec<(String, bool)>)> {
        let set = self.settings.get("tiles", TILES);
        let mut v = vec![];
        for g in set.split('/') {
            let mut w = g.split_whitespace();
            let name = w.next().unwrap_or("").replace('_', " ");
            let ids: Vec<(String, bool)> = w.map(|t| t.strip_suffix(":w").map_or((t.to_string(), false), |i| (i.to_string(), true))).filter(|(i, _)| self.app(i).is_some()).collect();
            if !ids.is_empty() {
                v.push((name, ids));
            }
        }
        v
    }

    fn set_tile(&mut self, id: &str, on: bool) {
        let set = self.settings.get("tiles", TILES);
        let mut out: Vec<String> = set.split_whitespace().filter(|t| t.trim_end_matches(":w") != id).map(String::from).collect();
        if on {
            out.push(id.to_string());
        }
        self.settings.set("tiles", &out.join(" "));
        self.hurt_pop();
    }

    /// The list: letters, and the programs under them.
    fn m_rows(&self, found: &[&App]) -> Vec<Spot> {
        let mut v = vec![];
        let mut last = String::new();
        for (i, a) in found.iter().enumerate() {
            let c = a.name.chars().next().unwrap_or(' ');
            let head = if c.is_alphabetic() { c.to_uppercase().to_string() } else { "#".to_string() };
            if head != last {
                v.push(Spot::Head(head.clone()));
                last = head;
            }
            v.push(Spot::Row(i));
        }
        v
    }

    fn m_spots(&self) -> Vec<(Rect, Spot)> {
        let Some(Pop::Launcher(p)) = &self.pop else { return vec![] };
        let r = self.m_start_rect();
        let found = self.found(p);
        let mut v = vec![];
        for (i, what) in ["Power", "Settings", "Pictures", "Documents", "Me"].into_iter().enumerate() {
            v.push((Rect::new(r.x, r.bottom() - 48 * (i as i32 + 1), 48, 48), Spot::Side(what)));
        }
        if !p.query.trim().is_empty() {
            let w = 300;
            let (x, y) = (r.x + 48, r.y + 12 + if self.search_wide() { 0 } else { 40 });
            let shown = ((r.bottom() - y - 34) / FOUND_LINE).max(1) as usize;
            for (k, i) in (p.top..found.len()).take(shown).enumerate() {
                // (a word stands over the first and over the others)
                let down = 24 + if k + p.top > 0 && p.top == 0 { 24 } else { 0 };
                v.push((Rect::new(x, y + down + k as i32 * FOUND_LINE, w, FOUND_LINE), Spot::Row(i)));
            }
            if p.sel < found.len() && r.w > w + 200 {
                let q = Rect::new(x + w + 12, r.y + 214, r.right() - x - w - 24, 34);
                v.push((q, Spot::Open));
                if !found[p.sel].id.contains(':') || found[p.sel].id.starts_with("mb:") || found[p.sel].id.starts_with("Apt:") {
                    v.push((q.shift(0, 38), Spot::Pin));
                    v.push((q.shift(0, 76), Spot::Tiled));
                }
            }
            return v;
        }
        let rows = self.m_rows(&found);
        for (k, s) in rows.into_iter().skip(p.top).take(((r.h - 16) / LINE) as usize).enumerate() {
            v.push((Rect::new(r.x + 48, r.y + 8 + k as i32 * LINE, LIST_W, LINE), s));
        }
        let (x0, mut y) = (r.x + 48 + LIST_W + 20, r.y + 14);
        for (name, ids) in self.tiles_now() {
            if y + 24 + 2 * UNIT > r.bottom() || x0 + 6 * UNIT > r.right() {
                break;
            }
            v.push((Rect::new(x0, y, 6 * UNIT, 20), Spot::Group(name)));
            y += 24;
            let mut x = 0;
            for (id, wide) in ids {
                let n = if wide { 4 } else { 2 };
                if x + n > 6 {
                    x = 0;
                    y += 2 * UNIT;
                }
                if y + 2 * UNIT > r.bottom() {
                    break;
                }
                v.push((Rect::new(x0 + x * UNIT, y, n * UNIT - 4, 2 * UNIT - 4), Spot::Tile(id)));
                x += n;
            }
            y += 2 * UNIT + 10;
        }
        v
    }

    fn m_shown_rows(&self) -> usize {
        let r = self.m_start_rect();
        match &self.pop {
            Some(Pop::Launcher(p)) if !p.query.trim().is_empty() => ((r.h - 80) / FOUND_LINE).max(1) as usize,
            _ => ((r.h - 16) / LINE).max(1) as usize,
        }
    }

    fn m_scroll(&mut self, n: i32) {
        let Some(Pop::Launcher(p)) = &self.pop else { return };
        let found = self.found(p);
        let all = if p.query.trim().is_empty() { self.m_rows(&found).len() } else { found.len() };
        let shown = self.m_shown_rows();
        if let Some(Pop::Launcher(p)) = &mut self.pop {
            p.top = (p.top as i32 + n).clamp(0, all.saturating_sub(shown) as i32) as usize;
        }
        self.hurt_pop();
    }

    /// Choose the thing with this number, and have it in sight.
    fn m_sel(&mut self, to: i32) {
        let Some(Pop::Launcher(p)) = &self.pop else { return };
        let found = self.found(p);
        let to = to.clamp(0, found.len().max(1) as i32 - 1) as usize;
        let row = if p.query.trim().is_empty() { self.m_rows(&found).iter().position(|s| *s == Spot::Row(to)).unwrap_or(0) } else { to };
        let shown = self.m_shown_rows();
        if let Some(Pop::Launcher(p)) = &mut self.pop {
            p.sel = to;
            p.moved = true;
            // (with the letter over it)
            p.top = p.top.min(row.saturating_sub(1)).max((row + 1).saturating_sub(shown));
        }
        self.hurt_pop();
    }

    fn m_start_pressed(&mut self, x: i32, y: i32, b: u8) {
        let Some((_, s)) = self.m_spots().into_iter().find(|(r, s)| r.contains(x, y) && !matches!(s, Spot::Group(_))) else { return };
        let Some(Pop::Launcher(p)) = &self.pop else { return };
        let of = |i: usize| self.found(p).get(i).map(|a| a.id.clone());
        let chosen = of(p.sel);
        let go = |d: &mut Desk, id: String| {
            d.end_pop();
            d.start(&id);
        };
        match s {
            Spot::Row(i) if b == 3 => {
                if let Some(id) = of(i).filter(|i| !i.starts_with("file:") && !i.starts_with("Help:")) {
                    self.m_program_menu(id, x, y);
                }
            }
            Spot::Tile(id) if b == 3 => self.m_program_menu(id, x, y),
            Spot::Row(i) => {
                if let Some(id) = of(i) {
                    go(self, id);
                }
            }
            Spot::Tile(id) => go(self, id),
            Spot::Head(h) => {
                // the letters: the next one that has something
                let found = self.found(p);
                let rows = self.m_rows(&found);
                let heads: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| matches!(r, Spot::Head(_))).map(|(i, _)| i).collect();
                let at = rows.iter().position(|r| *r == Spot::Head(h.clone())).unwrap_or(0);
                let next = heads.iter().find(|i| **i > at).copied().unwrap_or(0) as i32;
                let top = p.top as i32;
                self.m_scroll(next - top);
            }
            Spot::Side("Power") => {
                let at = Rect::new(x, y, 1, 1);
                self.open_menu(vec![("Lock".into(), Do::Lock), ("Log out".into(), Do::AskLogout), ("Restart".into(), Do::AskPower("reboot")), ("Shut down".into(), Do::AskPower("poweroff"))], at.x, at.y - 4 * ROW - 14);
            }
            Spot::Side(what) => match what {
                "Settings" => go(self, "mb:settings".into()),
                "Me" => go(self, "Settings:Face".into()),
                what => {
                    self.end_pop();
                    self.open(&home().join(what), false);
                }
            },
            Spot::Open => self.launcher_start(),
            Spot::Pin => {
                if let Some(id) = chosen {
                    self.act(if self.pins.contains(&id) { Do::Unpin(id) } else { Do::Pin(id) });
                    self.hurt_pop();
                }
            }
            Spot::Tiled => {
                if let Some(id) = chosen {
                    let on = self.has_tile(&id);
                    self.set_tile(&id, !on);
                }
            }
            Spot::Group(_) => {}
        }
    }

    fn has_tile(&self, id: &str) -> bool {
        self.tiles_now().iter().any(|(_, v)| v.iter().any(|t| t.0 == id))
    }

    fn m_program_menu(&mut self, id: String, x: i32, y: i32) {
        let pin = if self.pins.contains(&id) { ("Take off the taskbar".into(), Do::Unpin(id.clone())) } else { ("Keep on the taskbar".into(), Do::Pin(id.clone())) };
        let on = self.has_tile(&id);
        let tile = (if on { "Take off the tiles" } else { "Add to the tiles" }.to_string(), Do::Tile(id.clone(), !on));
        self.open_menu(vec![("Open".into(), Do::Start(id)), pin, tile], x, y);
    }

    fn m_draw_start(&self, c: &mut Canvas, r: Rect, p: &Launcher, l: &Look) {
        let found = self.found(p);
        let looks_up = !p.query.trim().is_empty();
        let (x, y) = self.pointer;
        let side = mix(l.panel, l.text, 12);
        c.fill(Rect::new(r.x + 1, r.y + 1, 47, r.h - 2), side);
        let lit = mix(l.panel, l.text, 28);
        if looks_up {
            self.m_draw_found(c, r, p, &found, l);
        } else {
            c.fill(Rect::new(r.x + 48 + LIST_W + 9, r.y + 14, 1, r.h - 28), mix(l.panel, l.text, 30));
        }
        for (q, s) in self.m_spots() {
            let over = q.contains(x, y);
            match s {
                Spot::Head(h) => {
                    if over {
                        c.fill(q, lit);
                    }
                    c.text(q.x + 14, q.y + 12, &h, l.accent);
                }
                Spot::Row(i) if !looks_up => {
                    let a = found[i];
                    if over || (p.moved && p.sel == i) {
                        c.fill(q, lit);
                    }
                    icons::sized(c, q.x + 12, q.y + 6, 24, icon_of(a), &a.sign, &a.cat);
                    c.text_fit(q.x + 46, q.y + 10, q.w - 56, &a.name, l.text);
                }
                Spot::Row(_) | Spot::Open | Spot::Pin | Spot::Tiled => {}
                Spot::Group(n) => {
                    c.text(q.x + 2, q.y + 2, &n, l.dim);
                }
                Spot::Tile(id) => {
                    let ground = mix(l.panel, l.text, 22);
                    c.fill(q, ground);
                    if over {
                        c.frame(q, 2, mix(l.panel, l.text, 110));
                    }
                    let Some(a) = self.app(&id) else { continue };
                    if id == "mb:calendar" {
                        // (today, large)
                        let t = sys::now();
                        let d = t.day.to_string();
                        let n = 3;
                        c.text_big(q.x + q.w - 14 - n * text_width(&d), q.y + 18, &d, l.text, n);
                        c.text(q.x + 10, q.y + 26, DAYS[t.weekday.clamp(0, 6) as usize], l.text);
                        c.text(q.x + 10, q.y + 44, MONTHS[t.month.clamp(0, 11) as usize], l.dim);
                    } else {
                        icons::sized(c, q.x + (q.w - 40) / 2, q.y + 20, 40, &a.id, &a.sign, &a.cat);
                    }
                    c.text_fit(q.x + 8, q.bottom() - 21, q.w - 12, &a.name, l.text);
                }
                Spot::Side(what) => {
                    if over {
                        c.fill(q.inset(1), lit);
                    }
                    let (x, y) = (q.x + 14, q.y + 14);
                    match what {
                        "Me" => crate::face::draw(c, Rect::new(q.x + 10, q.y + 10, 28, 28), &easy::first_name(), l),
                        "Power" => {
                            c.round(Rect::new(x + 1, y + 2, 18, 18), 9, l.text);
                            c.round(Rect::new(x + 3, y + 4, 14, 14), 7, if over { lit } else { side });
                            c.fill(Rect::new(x + 7, y, 6, 9), if over { lit } else { side });
                            c.fill(Rect::new(x + 9, y, 2, 10), l.text);
                        }
                        "Settings" => icons::sized(c, x - 1, y - 1, 22, "mb:settings", "", ""),
                        "Pictures" => icons::sized(c, x - 1, y - 1, 22, "mb:view", "", ""),
                        _ => icons::sized(c, x - 1, y - 1, 22, "Editor", "", ""),
                    }
                }
            }
        }
        // where one is in the list
        if !looks_up {
            let all = self.m_rows(&found).len();
            let shown = self.m_shown_rows();
            let bar = Rect::new(r.x + 48 + LIST_W + 2, r.y + 8, 4, r.h - 16);
            if all > shown && Rect::new(r.x + 48, r.y, LIST_W + 12, r.h).contains(x, y) {
                let h = bar.h * shown as i32 / all as i32;
                c.fill(Rect::new(bar.x, bar.y + (bar.h - h) * p.top as i32 / (all - shown) as i32, bar.w, h), mix(l.panel, l.text, 110));
            }
        }
    }

    fn m_draw_found(&self, c: &mut Canvas, r: Rect, p: &Launcher, found: &[&App], l: &Look) {
        let x0 = r.x + 48;
        if !self.search_wide() {
            let f = Rect::new(x0 + 10, r.y + 10, r.w - 68, 30);
            well(c, f, l);
            lens(c, f.x + 8, f.y + 8, l.dim);
            let x = c.text_fit(f.x + 30, f.y + 7, f.w - 40, &p.query, l.text);
            c.fill(Rect::new(x + 1, f.y + 7, 1, 16), l.text);
        }
        let y0 = r.y + 12 + if self.search_wide() { 0 } else { 40 };
        if let Some(t) = worked_out(&p.query) {
            c.text(x0 + 14, y0 + 4, "The sum", l.dim);
            c.text_big(x0 + 14, y0 + 34, &format!("= {}", t), l.text, 2);
            c.text(x0 + 14, y0 + 76, "Enter copies it.", l.dim);
            return;
        }
        if found.is_empty() {
            c.text(x0 + 14, y0 + 34, "Nothing found.", l.text);
            c.text_fit(x0 + 14, y0 + 56, 280, "Try another word, or fewer letters.", l.dim);
            return;
        }
        let rows: Vec<(Rect, usize)> = self.m_spots().into_iter().filter_map(|(q, s)| if let Spot::Row(i) = s { Some((q, i)) } else { None }).collect();
        for (q, i) in &rows {
            let a = found[*i];
            if *i == 0 && p.top == 0 {
                c.text(q.x + 14, q.y - 20, "Best match", l.dim);
            } else if *i == 1 && p.top == 0 {
                c.text(q.x + 14, q.y - 20, "More", l.dim);
            }
            if *i == p.sel {
                c.fill(*q, mix(l.panel, l.accent, 52));
                c.fill(Rect::new(q.x, q.y, 3, q.h), l.accent);
            } else if q.contains(self.pointer.0, self.pointer.1) {
                c.fill(*q, mix(l.panel, l.text, 24));
            }
            icons::sized(c, q.x + 12, q.y + 6, 32, icon_of(a), &a.sign, &a.cat);
            c.text_fit(q.x + 54, q.y + 5, q.w - 62, &a.name, l.text);
            let kind = match a.cat.as_str() { "setting" => "Setting", "recent" => "File", "help" => "Help", _ => "Program" };
            c.text_fit(q.x + 54, q.y + 22, q.w - 62, kind, l.dim);
        }
        // the chosen one, large
        let d = Rect::new(x0 + 312, r.y + 12, r.right() - x0 - 324, r.h - 24);
        let Some(a) = found.get(p.sel).filter(|_| d.w > 180) else { return };
        c.fill(d, l.well);
        icons::sized(c, d.x + (d.w - 64) / 2, d.y + 26, 64, icon_of(a), &a.sign, &a.cat);
        c.text_center(Rect::new(d.x + 8, d.y + 104, d.w - 16, 16), &a.name, l.text);
        for (i, t) in wrap(&a.help, d.w - 40).iter().take(3).enumerate() {
            c.text_center(Rect::new(d.x + 8, d.y + 128 + 17 * i as i32, d.w - 16, 16), t, l.dim);
        }
        c.fill(Rect::new(d.x + 16, d.y + 190, d.w - 32, 1), mix(l.well, l.text, 30));
        for (q, s) in self.m_spots() {
            let t = match s {
                Spot::Open => "Open",
                Spot::Pin if self.pins.contains(&a.id) => "Take off the taskbar",
                Spot::Pin => "Keep on the taskbar",
                Spot::Tiled if self.has_tile(&a.id) => "Take off the tiles",
                Spot::Tiled => "Add to the tiles",
                _ => continue,
            };
            if q.contains(self.pointer.0, self.pointer.1) {
                c.fill(q, mix(l.well, l.text, 24));
            }
            c.text(q.x + 22, q.y + 9, t, if t == "Open" { l.accent } else { l.text });
        }
    }

    // --- all windows at once ---------------------------------------------------------------------------
    fn toggle_overview(&mut self) {
        if matches!(self.pop, Some(Pop::Overview(_))) {
            return self.end_pop();
        }
        let (l, theme, space) = (self.look, self.theme, self.space);
        let mut v = vec![];
        for w in self.windows.iter_mut().filter(|w| w.space == space) {
            // a picture of it as it is
            let at = w.rect;
            let mut c = Canvas::new(at.w, at.h);
            w.rect = Rect::new(0, 0, at.w, at.h);
            w.draw(&mut c, &l, &theme, false, None);
            w.rect = at;
            v.push((w.id, Img { w: c.w, h: c.h, px: c.px.into_iter().map(|p| p | 0xff000000).collect() }));
        }
        v.reverse();
        self.show_pop(Pop::Overview(v));
        self.m_fit_overview();
    }

    /// The pictures in the size they are shown.
    fn m_fit_overview(&mut self) {
        let at = self.m_views();
        if let Some(Pop::Overview(v)) = &mut self.pop {
            for (id, i) in v.iter_mut() {
                if let Some((r, _)) = at.iter().find(|(_, s)| *s == View::Win(*id)) {
                    *i = i.sized(r.w, r.h - 26);
                }
            }
        }
        self.hurt_all();
    }

    fn m_views(&self) -> Vec<(Rect, View)> {
        let Some(Pop::Overview(v)) = &self.pop else { return vec![] };
        let a = self.work();
        let mut out = vec![];
        // the desktops along the upper edge
        let (w, h) = (168, 96);
        let x0 = a.x + (a.w - 4 * w - 3 * 14) / 2;
        for i in 0..SPACES {
            out.push((Rect::new(x0 + i as i32 * (w + 14), a.y + 18, w, h + 22), View::Space(i)));
        }
        let b = Rect::new(a.x + 24, a.y + h + 64, a.w - 48, a.h - h - 84);
        let n = v.len() as i32;
        if n == 0 || b.h < 60 {
            return out;
        }
        // as many columns as make them largest
        let cols = (1..=n).max_by_key(|k| {
            let rows = (n + k - 1) / k;
            let (w, h) = (b.w / k - 24, b.h / rows - 50);
            w.min(h * 16 / 10).max(1)
        }).unwrap_or(1);
        let rows = (n + cols - 1) / cols;
        let cell = (b.w / cols, b.h / rows);
        for (i, (id, _)) in v.iter().enumerate() {
            let Some(q) = self.windows.iter().find(|w| w.id == *id).map(|w| w.rect) else { continue };
            let (c, r) = (i as i32 % cols, i as i32 / cols);
            let last = if r == rows - 1 { (cols * rows - n) * cell.0 / 2 } else { 0 };
            let (mw, mh) = ((cell.0 - 24).max(20), (cell.1 - 50).max(20));
            let k = (mw as f32 / q.w as f32).min(mh as f32 / q.h as f32).min(1.0);
            let (w, h) = (((q.w as f32 * k) as i32).max(20), ((q.h as f32 * k) as i32).max(12) + 26);
            let at = Rect::new(b.x + last + c * cell.0 + (cell.0 - w) / 2, b.y + r * cell.1 + (cell.1 - h) / 2, w, h);
            out.push((Rect::new(at.right() - 30, at.y, 30, 26), View::Close(*id)));
            out.push((at, View::Win(*id)));
        }
        out
    }

    fn m_view_pressed(&mut self, x: i32, y: i32) {
        match self.m_views().into_iter().find(|(r, _)| r.contains(x, y)).map(|(_, v)| v) {
            Some(View::Win(id)) => {
                self.end_pop();
                self.set_focus(Some(id));
            }
            Some(View::Close(id)) => {
                if let Some(Pop::Overview(v)) = &mut self.pop {
                    v.retain(|w| w.0 != id);
                }
                self.wish_close(id);
                self.hurt_all();
            }
            Some(View::Space(n)) => {
                self.end_pop();
                self.go_space(n);
            }
            None => self.end_pop(),
        }
    }

    fn m_draw_overview(&self, c: &mut Canvas, l: &Look, v: &[(u32, Img)]) {
        let a = self.work();
        c.blit(&self.wall.px, self.wall.w, self.wall.h, 0, 0);
        self.m_draw_rail(c, l);
        c.shade(a, 0x0b0d10, 170);
        let (x, y) = self.pointer;
        let views = self.m_views();
        for (r, s) in &views {
            let over = r.contains(x, y);
            match s {
                View::Space(i) => {
                    let q = Rect::new(r.x, r.y, r.w, r.h - 22);
                    if *i == self.space || over {
                        c.frame(q.inset(-3), 2, if *i == self.space { l.accent } else { 0xb4bac4 });
                    }
                    // the desktop, very small
                    c.stretch(&self.wall.px, self.wall.w, self.wall.h, q);
                    let k = (q.w as f32 / self.size.0 as f32, q.h as f32 / self.size.1 as f32);
                    for w in self.windows.iter().filter(|w| w.space == *i && !w.minimised) {
                        let m = |v: i32, k: f32| (v as f32 * k) as i32;
                        let b = Rect::new(q.x + m(w.rect.x, k.0), q.y + m(w.rect.y, k.1), m(w.rect.w, k.0).max(4), m(w.rect.h, k.1).max(4)).and(q);
                        c.fill(b, mix(l.panel, l.text, 80));
                        c.fill(b.inset(1), l.panel);
                    }
                    c.text_center(Rect::new(r.x, r.bottom() - 18, r.w, 16), &format!("Desktop {}", i + 1), 0xf4f6f9);
                }
                View::Win(id) => {
                    let Some(w) = self.windows.iter().find(|w| w.id == *id) else { continue };
                    if over {
                        c.fill(r.inset(-4), mix(0x16181c, 0xffffff, 60));
                    }
                    w.icon(c, r.x + 4, r.y + 5, 1);
                    c.text_fit(r.x + 26, r.y + 5, r.w - 60, &w.title, 0xf4f6f9);
                    if let Some((_, i)) = v.iter().find(|p| p.0 == *id) {
                        i.draw(c, r.x, r.y + 26);
                    }
                }
                View::Close(_) => {}
            }
        }
        for (r, s) in &views {
            if let View::Close(id) = s {
                let near = views.iter().any(|(q, t)| *t == View::Win(*id) && q.contains(x, y));
                if near {
                    let on = r.contains(x, y);
                    if on {
                        c.fill(*r, 0xd9303e);
                    }
                    (0..9).for_each(|k| {
                        c.put(r.x + 11 + k, r.y + 9 + k, 0xffffff);
                        c.put(r.x + 19 - k, r.y + 9 + k, 0xffffff);
                    });
                }
            }
        }
        if v.is_empty() {
            c.text_center(a, "No windows on this desktop", 0xb4bac4);
        }
    }

    // --- the panel at the side -----------------------------------------------------------------------------
    fn m_draw_side(&self, c: &mut Canvas, r: Rect, l: &Look) {
        let (x, y) = self.pointer;
        c.text(r.x + 16, r.y + 14, "Messages", l.text);
        let clear = Desk::m_clear(r);
        if !self.past.is_empty() {
            c.text(clear.right() - text_width("Clear all"), clear.y + 2, "Clear all", if clear.contains(x, y) { l.accent } else { l.dim });
        }
        let low = self.quick_buttons(r)[0].0.y - 60;
        let mut at = r.y + 44;
        if self.past.is_empty() {
            c.text_center(Rect::new(r.x, r.y + 90, r.w, 16), "Nothing new", l.dim);
        }
        for (title, text, when) in self.past.iter().rev() {
            let lines: Vec<String> = wrap(text, r.w - 60).into_iter().take(3).collect();
            let h = 34 + 17 * lines.len() as i32;
            if at + h > low - 30 {
                break;
            }
            let q = Rect::new(r.x + 12, at, r.w - 24, h);
            c.fill(q, l.well);
            c.text_fit(q.x + 12, q.y + 7, q.w - 70, title, l.text);
            c.text(q.right() - 12 - text_width(when), q.y + 7, when, l.dim);
            for (i, t) in lines.iter().enumerate() {
                c.text(q.x + 12, q.y + 25 + 17 * i as i32, t, l.dim);
            }
            at += h + 6;
        }
        // the switches
        let [net, bat, _, vol, _] = &self.status;
        let power = if bat.is_empty() { String::new() } else { format!("Battery {}{}", bat.trim_end_matches('+'), if bat.ends_with('+') { ", charging" } else { "" }) };
        c.text(r.x + 16, low - 22, &power, l.dim);
        c.fill(Rect::new(r.x + 12, low, r.w - 24, 1), mix(l.panel, l.text, 36));
        let bar = self.volume_bar(r);
        let v = vol.parse::<i32>().ok();
        speaker(c, r.x + 16, bar.y - 5, v, l);
        meter(c, bar, v.unwrap_or(0), 100, l);
        if !vol.is_empty() {
            c.fill(Rect::new(bar.x + v.unwrap_or(0) * bar.w / 100 - 4, bar.y - 6, 8, bar.h + 12), l.accent);
        }
        let t = if vol.is_empty() { "none".into() } else { v.map_or("off".into(), |v| v.to_string()) };
        c.text(r.right() - 14 - text_width(&t), bar.y - 5, &t, l.dim);
        for (q, t) in self.quick_buttons(r) {
            let on = match t {
                "Night light" => self.warm > 0,
                "Mute" => !vol.is_empty() && v.is_none(),
                "Quiet" => self.set_on("quiet"),
                "Wi-Fi" => !net.is_empty() && !net.to_lowercase().contains("offline") && !net.to_lowercase().starts_with("no "),
                _ => false,
            };
            c.fill(q, if on { l.accent } else { mix(l.panel, l.text, if q.contains(x, y) { 44 } else { 24 }) });
            let ink = if on { l.on_accent } else { l.text };
            let id = match t { "Night light" => "Settings:Night", "Mute" => "Sound", "Quiet" => "Settings:Notes", "Wi-Fi" => "Settings:Wi-Fi", "Screenshot" => "mb:view", "Looks" => "mb:looks", "Lock" => "Lock", _ => "mb:settings" };
            if on {
                c.fill(Rect::new(q.x + 6, q.y + 6, 24, 24), 0xffffff);
            }
            icons::sized(c, q.x + 8, q.y + 8, 20, id, "", "");
            let t = match t { "Wi-Fi" if on => net.clone(), "Screenshot" => "Capture".into(), t => t.to_string() };
            c.text_fit(q.x + 8, q.bottom() - 20, q.w - 12, &t, ink);
        }
    }

    fn m_clear(r: Rect) -> Rect {
        Rect::new(r.right() - 90, r.y + 12, 76, 20)
    }

    /// Keep what was said, for the panel at the side.
    fn remember(&mut self, title: &str, text: &str) {
        if title == "Volume" {
            return;
        }
        let when = clock_text(&sys::now(), false);
        self.past.push((title.to_string(), text.to_string(), when));
        if self.past.len() > 20 {
            self.past.remove(0);
        }
        self.news += 1;
    }

    fn show_desktop(&mut self) {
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
}

/// A magnifying glass, 14 pixels.
fn lens(c: &mut Canvas, x: i32, y: i32, ink: Color) {
    for (a, b, w, h) in [(3, 0, 5, 1), (3, 10, 5, 1), (0, 3, 1, 5), (10, 3, 1, 5), (1, 1, 2, 2), (8, 1, 2, 2), (1, 8, 2, 2), (8, 8, 2, 2), (10, 10, 2, 2), (12, 12, 2, 2)] {
        c.fill(Rect::new(x + a, y + b, w, h), ink);
    }
}

fn speaker(c: &mut Canvas, x: i32, y: i32, v: Option<i32>, l: &Look) {
    c.fill(Rect::new(x, y + 4, 4, 6), l.text);
    (0..4).for_each(|i| c.fill(Rect::new(x + 4 + i, y + 3 - i, 1, 8 + 2 * i), l.text));
    for (i, least) in [1, 34, 67].into_iter().enumerate() {
        if v.is_some_and(|v| v >= least) {
            let i = i as i32;
            c.fill(Rect::new(x + 10 + i * 3, y + 5 - i, 1, 4 + 2 * i), l.text);
        }
    }
}

fn clock_text(t: &sys::Tm, seconds: bool) -> String {
    let hour = if crate::look::twelve() { (t.hour + 11) % 12 + 1 } else { t.hour };
    if seconds { format!("{:02}:{:02}:{:02}", hour, t.min, t.sec) } else { format!("{:02}:{:02}", hour, t.min) }
}
