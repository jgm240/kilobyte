// (Part of form.rs.) How a program's page looks: a head with its picture and
// name, cards to click instead of a list to select from, text to read, and
// large, quiet pages where there is only something to say.

/// What a line of a menu says, taken apart.
struct Line {
    name: String,
    more: String,
    /// Something that is switched on or off.
    switch: Option<bool>,
    icon: String,
    sign: String,
}

const HEAD: i32 = 66;

/// Kilobyte's own words for things that are called something else here.
pub fn ours(t: &str) -> String {
    if t.trim() == "Swap" {
        return "Memory".into();
    }
    let mut t = t.to_string();
    for (a, b) in [
        ("News Feeds", "News"), ("BBS Dialer", "Bulletin Boards"), ("Desktop Tiles", "Weather and News"), ("Show the tiles", "Show them"), ("Kilobyte Update", "Update"), ("the Program Manager", "the desktop"), ("The Program Manager", "The desktop"), ("Program Manager", "Desktop"), ("Kilobyte Desktop", "Megabyte"), ("Kilobyte Windows", "Megabyte"),
        ("KBFind", "Find"), ("More programs", "Programs > Installed"), ("Settings > Colour theme", "Settings > Colours"), ("Kilobyte", "Megabyte"), ("alsamixer", "Sound"), (" in this terminal", " as text"), ("on-line", "online"), ("On-line", "Online"),
    ] {
        if t.contains(a) {
            t = t.replace(a, b);
        }
    }
    t
}

/// A picture for what a line is about.
fn picture_for(t: &str) -> Option<&'static str> {
    const KNOWN: &[(&str, &str)] = &[
        ("wi-fi hotspot", "Settings:Hotspot"), ("wi-fi", "Settings:Wi-Fi"), ("wireless", "Settings:Wi-Fi"), ("bluetooth", "Settings:Bluetooth"), ("printer", "Print"), ("print", "Print"), ("qr", "Find"), ("scan", "Find"), ("search", "Find"), ("find", "Find"),
        ("look up", "Find"), ("undo", "Restart"), ("put back", "Restart"), ("bring back", "Restart"), ("restore", "Restart"), ("remove", "Trash"), ("delete", "Trash"), ("forget", "Trash"), ("throw", "Trash"), ("empty", "Trash"), ("uninstall", "Trash"), ("stop follow", "Trash"),
        ("write a new", "add"), ("start a new", "add"), ("add ", "add"), ("new ", "add"), ("connect", "add"), ("create", "add"), ("install", "Install"), ("download", "Install"), ("update", "Settings:Update"), ("newer", "Settings:Update"), ("save", "Install"),
        ("password", "Settings:Password"), ("lock", "Lock"), ("speaks", "Sound"), ("voice", "Sound"), ("speech", "Sound"), ("volume", "Sound"), ("sound", "Sound"), ("podcast", "Podcasts"), ("episode", "Podcasts"), ("music", "Music"), ("song", "Music"),
        ("camera", "Camera"), ("photo", "Pictures"), ("picture", "Pictures"), ("video", "Video"), ("film", "Video"), ("dvd", "Disc"), ("disc", "Disc"), ("read your", "Feeds"), ("feed", "Feeds"), ("news", "Feeds"), ("headline", "Feeds"), ("weather", "Today"),
        ("temperature", "Today"), ("city", "Today"), ("translate", "Dictionary"), ("language", "Dictionary"), ("word", "Dictionary"), ("mail", "Mail"), ("user", "Users"), ("somebody", "Users"), ("name", "Users"), ("log in", "Users"), ("keyboard", "Keyboard"), ("layout", "Keyboard"),
        ("keys", "Keyboard"), ("about", "mb:about"), ("how to", "Help"), ("help", "Help"), ("setting", "Settings"), ("option", "Settings"), ("time", "Clock"), ("clock", "Clock"), ("date", "Agenda"), ("minutes", "Clock"), ("folder", "Files"), ("browse", "Files"), ("file", "Files"),
        ("backup", "Backup"), ("copy", "Backup"), ("usb", "USB"), ("stick", "USB"), ("drive", "Network"), ("web", "Web"), ("site", "Web"), ("link", "Web"), ("address", "Web"), ("network", "Settings:Network"), ("server", "BBSHost"), ("remote", "Remote"), ("board", "BBS"),
        ("dial", "BBS"), ("chat", "Chat"), ("message", "Messenger"), ("tag", "Notes"), ("note", "Notes"), ("card", "Cardfile"), ("play", "Video"), ("game", "games"), ("quality", "Settings"), ("memory", "mb:monitor"), ("swap", "mb:monitor"), ("prompt", "Terminal"), ("desktop", "OpenX"),
        ("start-up", "Install"), ("letters", "Editor"), ("text", "Editor"), ("contrast", "mb:looks"), ("screen", "OpenX"), ("run ", "Video"), ("show", "OpenX"), ("speed", "mb:monitor"), ("version", "Settings:Update"), ("processor", "mb:monitor"), ("disk", "Backup"), ("licence", "Dictionary"), ("kernel", "Settings"), ("computer", "OpenX"), ("open", "Files"),
    ];
    let t = format!(" {} ", t.to_lowercase());
    KNOWN.iter().filter_map(|(k, v)| t.find(k).filter(|i| !t[..*i].ends_with(char::is_alphanumeric)).map(|i| (i, *v))).min_by_key(|(i, _)| *i).map(|(_, v)| v)
}

/// Is this name only for the program that asks ("Autologin"), so that it says nothing here?
fn only_a_name(tag: &str, text: &str, i: usize) -> bool {
    let t = text.trim_start_matches(['»', '·', '•', ' ']);
    let begins = t.chars().next().is_some_and(|c| c.is_uppercase() || (c.is_ascii_digit() && t.len() > 4));
    tag.parse() == Ok(i + 1) && t.chars().count() > 3 || tag.starts_with('<') || (begins && !tag.contains(' ') && !tag.contains('.') && tag.chars().count() < 14 && tag.parse::<i64>().is_err())
}

impl Form {
    fn line_of(&self, i: usize) -> Line {
        let Kind::List { items, marks } = &self.kind else { return Line { name: String::new(), more: String::new(), switch: None, icon: String::new(), sign: String::new() } };
        let it = &items[i];
        let text = it.text.plain();
        let text = text.trim().trim_start_matches(['»', '·', '•']).trim();
        // columns made with spaces
        let mut parts: Vec<String> = text.split("  ").map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
        if !self.no_tags && (text.is_empty() || !only_a_name(&it.tag, text, i)) {
            parts.insert(0, it.tag.clone());
        }
        let mut name = if parts.is_empty() { it.tag.clone() } else { parts.remove(0) };
        let mut more = parts.join("   ");
        let mut switch = None;
        // "Weather for: Vienna"
        if let Some((a, b)) = name.clone().split_once(": ").filter(|(a, b)| a.chars().count() < 44 && !b.is_empty() && *marks == Marks::None) {
            match b.trim() {
                "ON" | "on" => switch = Some(true),
                "OFF" | "off" => switch = Some(false),
                b => more = if more.is_empty() { b.to_string() } else { format!("{}   {}", b, more) },
            }
            name = a.to_string();
        }
        if more.is_empty() {
            more = it.help.clone();
        }
        let icon = if *marks == Marks::None {
            let ends = name.rsplit_once('.').is_some_and(|(_, e)| (2..5).contains(&e.len()) && e.chars().all(char::is_alphanumeric));
            if ends { icons::file_kind(&name, false).to_string() } else { picture_for(&name).or_else(|| picture_for(&it.tag)).or_else(|| picture_for(&more)).unwrap_or("").to_string() }
        } else {
            String::new()
        };
        let sign = name.chars().filter(|c| c.is_alphanumeric()).take(2).collect();
        Line { name, more, switch, icon, sign }
    }

    /// The button that leads back, if this is not the program's first page.
    fn has_back(&self) -> bool {
        self.buttons.iter().any(|b| b.code == 1 && matches!(b.label.as_str(), "Back" | "Cancel" | "Later"))
    }
    /// A click on a card opens it. (Where there is more to do with what is
    /// chosen, "Delete" for example, a click only chooses.)
    fn is_menu(&self) -> bool {
        matches!(self.kind, Kind::List { marks: Marks::None, .. }) && !self.buttons.iter().any(|b| b.code > 1)
    }

    /// The program's picture and the title; gives the room under it.
    fn draw_head(&mut self, c: &mut Canvas, r: Rect, l: &Look) -> Rect {
        let band = mix(l.panel, l.accent, 26);
        c.fill(Rect::new(r.x, r.y, r.w, HEAD), band);
        c.fill(Rect::new(r.x, r.y + HEAD, r.w, 1), mix(band, l.accent, 90));
        let mut x = r.x + 16;
        let menu = self.is_menu() || matches!(self.kind, Kind::Text { edit: false, .. });
        let back = menu && self.has_back();
        for b in self.buttons.iter_mut() {
            b.rect = Rect::default();
            if back && b.code == 1 {
                b.rect = Rect::new(x, r.y + 17, 32, 32);
            }
        }
        if back {
            let q = Rect::new(x, r.y + 17, 32, 32);
            let on = self.buttons.get(self.btn).is_some_and(|b| b.code == 1);
            button(c, q, "", l, on);
            let ink = if on { l.on_accent } else { l.text };
            for i in 0..6 {
                c.fill(Rect::new(q.x + 12 + i, q.y + 15 - i, 2, 2), ink);
                c.fill(Rect::new(q.x + 12 + i, q.y + 15 + i, 2, 2), ink);
            }
            x += 44;
        }
        let t = Rect::new(x, r.y + 11, 44, 44);
        c.chip(t, mix(l.panel, l.accent, 80));
        icons::draw(c, t.x + 6, t.y + 6, 2, &self.icon.0, &self.icon.1, &self.icon.2);
        x += 58;
        let wide = (r.right() - x - 16).max(20);
        let more = self.text.plain().replace('\n', " ").replace("~/", "").trim_end_matches(':').to_string();
        let short = !self.text.mono && text_width(&more) <= wide && !more.is_empty();
        let n = if text_width(&self.title) * 2 <= wide { 2 } else { 1 };
        let y = r.y + match (n, short) { (2, true) => 7, (2, false) => 17, (_, true) => 15, _ => 25 };
        crate::words::raw(|| c.text_big(x, y, &fit(&self.title, wide / n), l.text, n));
        if short {
            c.text_fit(x, r.y + 43, wide, &more, mix(l.text, band, 90));
        }
        if self.waiting.is_some_and(|w| w.elapsed() > Duration::from_millis(500)) {
            self.draw_spin(c, r.right() - 34, r.y + 14, l);
        }
        let mut y = r.y + HEAD + 12;
        if !short && !self.text.empty() {
            let th = self.text.height(r.w - 36).min((r.h - HEAD) / 2);
            self.text.draw(c, Rect::new(r.x + 18, y, r.w - 36, th), l);
            y += th + 10;
        }
        Rect::new(r.x, y, r.w, r.bottom() - y)
    }

    fn draw_page(&mut self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        c.fill(r, l.panel);
        let b = self.draw_head(c, r, l);
        let menu = self.is_menu();
        let reading = matches!(self.kind, Kind::Text { edit: false, .. });
        let below = self.buttons.iter().any(|b| if menu || reading { b.code > 1 } else { true });
        let foot = if below { BTN + 24 } else { 12 };
        let i = Rect::new(b.x + 14, b.y, b.w - 28, b.h - foot);
        match &self.kind {
            Kind::List { .. } => self.draw_menu(c, i, l, active),
            Kind::Pick { .. } => self.draw_list(c, i, l, active),
            Kind::Text { edit: false, .. } => self.draw_prose(c, i, l),
            _ => self.draw_body(c, i, l, active),
        }
        if below {
            // (what a click on a card does needs no button)
            let keep: Vec<Rect> = self.buttons.iter().map(|b| b.rect).collect();
            self.place_buttons(Rect::new(r.x + 16, r.bottom() - BTN - 12, r.w - 32, BTN));
            if menu || reading {
                let right = r.right() - 16;
                let mut x = right;
                for (b, k) in self.buttons.iter_mut().zip(keep) {
                    if b.code < 2 {
                        b.rect = k;
                    } else {
                        x -= b.rect.w;
                        b.rect.x = x;
                        x -= 8;
                    }
                }
            }
            for (n, b) in self.buttons.iter().enumerate().filter(|(_, b)| !(menu || reading) || b.code > 1) {
                button(c, b.rect, &b.label, l, active && n == self.btn && self.waiting.is_none());
            }
        }
    }

    /// Something to say or one thing to ask, with nothing behind it.
    fn draw_empty(&mut self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        c.fill(r, l.panel);
        let band = Rect::new(r.x, r.y, r.w, r.h * 30 / 100);
        c.fill(band, mix(l.panel, l.accent, 26));
        c.fill(Rect::new(r.x, band.bottom(), r.w, 1), mix(l.panel, l.accent, 100));
        let t = Rect::new(r.x + r.w / 2 - 40, band.bottom() - 40, 80, 80);
        c.chip(t, l.panel);
        c.chip(t.inset(4), mix(l.panel, l.accent, 80));
        icons::draw(c, t.x + 16, t.y + 16, 3, &self.icon.0, &self.icon.1, &self.icon.2);
        let mut y = t.bottom() + 10;
        if !self.title.is_empty() {
            let n = if text_width(&self.title) * 2 < r.w - 40 { 2 } else { 1 };
            let w = text_width(&self.title) * n;
            crate::words::raw(|| c.text_big(r.x + (r.w - w) / 2, y, &fit(&self.title, (r.w - 20) / n), l.text, n));
            y += 17 * n + 10;
        }
        let w = (r.w - 60).min(self.text.widest().clamp(260, 480));
        let bh = self.body_height(w);
        let foot = if self.buttons.is_empty() { 16 } else { BTN + 30 };
        let th = self.text.height(w).min((r.bottom() - foot - bh - 12 - y).max(0));
        // short text stands in the middle, more of it reads better from the left
        let middle = !self.text.mono && self.text.wrapped(w).len() <= 5;
        for (i, s) in self.text.wrapped(w).into_iter().enumerate() {
            let q = y + i as i32 * 17;
            if q + 17 <= y + th {
                let x = if middle { r.x + (r.w - self.text.width(s)) / 2 } else { r.x + (r.w - w) / 2 };
                self.text.line(c, x, q, s, l, None);
            }
        }
        y += th + 14;
        if bh > 0 {
            self.draw_body(c, Rect::new(r.x + (r.w - w) / 2, y, w, bh), l, active);
            y += bh + 16;
        } else {
            self.body = Rect::default();
        }
        if matches!(self.kind, Kind::Info) || self.waiting.is_some_and(|w| w.elapsed() > Duration::from_millis(500)) {
            self.draw_spin(c, r.x + r.w / 2 - 7, y + 4, l);
        }
        let all = self.buttons_wide() - 8;
        self.place_buttons(Rect::new(r.x + (r.w - all) / 2, y.min(r.bottom() - BTN - 12), all, BTN));
        if self.waiting.is_none() {
            self.draw_buttons(c, l, active);
        }
    }

    /// Cards to click, or rows with marks.
    fn draw_menu(&mut self, c: &mut Canvas, r: Rect, l: &Look, active: bool) {
        self.body = r;
        self.spots.clear();
        let n = self.count();
        let lines: Vec<Line> = (0..n).map(|i| self.line_of(i)).collect();
        let marks = if let Kind::List { marks, .. } = &self.kind { *marks } else { Marks::None };
        let cards = marks == Marks::None;
        let tall = cards && lines.iter().any(|l| !l.more.is_empty() && !l.more.starts_with("▂"));
        let longest = lines.iter().map(|l| text_width(&l.name).max(text_width(&l.more) * 3 / 4)).max().unwrap_or(0);
        self.cols = if cards && r.w >= 520 && n > 3 && n <= 24 && longest + 70 < r.w / 2 { 2 } else { 1 };
        let cols = self.cols as i32;
        let (h, gap) = if !cards { (34, 0) } else if tall { (52, 7) } else { (42, 7) };
        let rows = ((r.h + gap) / (h + gap)).max(1);
        self.rows = (rows * cols) as usize;
        let all = (n as i32 + cols - 1) / cols;
        // (`top` is the first card in sight; keep whole rows)
        self.top = self.top.min(((all - rows).max(0) * cols) as usize) / self.cols * self.cols;
        if self.cur < self.top && self.follow {
            self.top = self.cur / self.cols * self.cols;
        } else if self.cur >= self.top + self.rows && self.follow {
            self.top = (self.cur / self.cols + 1 - rows as usize) * self.cols;
        }
        self.follow = false;
        let bar = if all > rows { 12 } else { 0 };
        let w = (r.w - bar - (cols - 1) * gap) / cols;
        if !cards {
            well(c, Rect::new(r.x, r.y, r.w, (rows.min(all) * h + 8).min(r.h)), l);
        }
        let old = c.push_clip(r);
        for (k, i) in (self.top..n).take(self.rows).enumerate() {
            let k = k as i32;
            let q = Rect::new(r.x + k % cols * (w + gap), r.y + k / cols * (h + gap) + if cards { 0 } else { 4 }, w, h);
            let q = if cards { q } else { Rect::new(q.x + 4, q.y, q.w - 8, q.h) };
            let on = i == self.cur && active;
            let t = &lines[i];
            if cards {
                c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
                c.chip_in(q, 1, if on { mix(l.panel, l.accent, 60) } else { mix(l.panel, l.text, 14) });
                if tall {
                    icons::draw(c, q.x + 11, q.y + 10, 2, &t.icon, &t.sign, &self.icon.2);
                } else {
                    icons::draw(c, q.x + 13, q.y + 13, 1, &t.icon, &t.sign, &self.icon.2);
                }
                let x = q.x + if tall { 55 } else { 41 };
                let mut right = q.right() - 28;
                if let Some(s) = t.switch {
                    right -= 28;
                    let b = Rect::new(q.right() - 50, q.y + (h - 18) / 2, 36, 18);
                    c.round(b, 8, if s { l.accent } else { mix(l.panel, l.text, 70) });
                    c.round(Rect::new(if s { b.right() - 16 } else { b.x + 2 }, b.y + 2, 14, 14), 6, if s { l.on_accent } else { l.panel });
                } else if self.is_menu() {
                    let (x, y) = (q.right() - 18, q.y + h / 2 - 1);
                    for d in 0..4 {
                        let ink = if on { l.accent } else { mix(l.panel, l.text, 110) };
                        c.fill(Rect::new(x + d, y - 3 + d, 2, 1), ink);
                        c.fill(Rect::new(x + d, y + 4 - d, 2, 1), ink);
                    }
                }
                let two = tall && !t.more.is_empty();
                crate::words::raw(|| c.text_fit(x, q.y + if two { 9 } else { (h - 16) / 2 }, right - x, &t.name, l.text));
                if two {
                    c.text_fit(x, q.y + 27, right - x, &t.more, l.dim);
                } else if !t.more.is_empty() {
                    let m = text_width(&t.more).min(right - x);
                    c.text_fit(right - m, q.y + (h - 16) / 2, m, &t.more, l.dim);
                }
            } else {
                if on {
                    c.chip(q, mix(l.well, l.accent, 60));
                }
                let set = matches!(&self.kind, Kind::List { items, .. } if items[i].on);
                let b = Rect::new(q.x + 10, q.y + 9, 16, 16);
                let rim = if set { l.accent } else { mix(l.well, l.text, 120) };
                if marks == Marks::One {
                    c.round(b, 8, rim);
                    c.round(b.inset(2), 6, l.well);
                    if set {
                        c.round(b.inset(4), 4, l.accent);
                    }
                } else {
                    c.round(b, 4, rim);
                    if set {
                        for d in 0..3 {
                            c.fill(Rect::new(b.x + 3 + d, b.y + 7 + d, 2, 2), l.on_accent);
                        }
                        for d in 0..6 {
                            c.fill(Rect::new(b.x + 6 + d, b.y + 9 - d, 2, 2), l.on_accent);
                        }
                    } else {
                        c.round(b.inset(2), 2, l.well);
                    }
                }
                let x = q.x + 36;
                let end = crate::words::raw(|| c.text_fit(x, q.y + 9, q.right() - x - 8, &t.name, l.text));
                if !t.more.is_empty() && end + 40 < q.right() {
                    c.text_fit(end + 14, q.y + 9, q.right() - end - 22, &t.more, l.dim);
                }
            }
            self.spots.push((i, q));
        }
        if n == 0 {
            c.text_center(Rect::new(r.x, r.y + 30, r.w, 20), "Nothing here yet", l.dim);
        }
        c.set_clip(old);
        scroll_mark(c, Rect::new(r.right() - 7, r.y, 7, r.h), self.top as i32 / cols, rows, all, l);
    }

    /// Text to read, in the desktop's own letters; tables keep their columns.
    fn draw_prose(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        well(c, r, l);
        self.body = r;
        let i = Rect::new(r.x + 16, r.y + 12, r.w - 42, r.h - 24);
        if self.prose.as_ref().map(|p| p.0) != Some(i.w) {
            let text = if let Kind::Text { area, .. } = &self.kind { area.text() } else { String::new() };
            self.prose = Some((i.w, prose(&ours(&text), i.w)));
        }
        let Some((_, lines)) = &self.prose else { return };
        self.rows = (i.h / 18).max(1) as usize;
        self.top = self.top.min(lines.len().saturating_sub(self.rows));
        let old = c.push_clip(Rect::new(r.x + 2, i.y, r.w - 4, i.h));
        for (k, (kind, t)) in lines.iter().skip(self.top).take(self.rows + 1).enumerate() {
            let y = i.y + k as i32 * 18;
            match kind {
                'h' => {
                    c.text(i.x, y, t, l.accent);
                }
                'm' => {
                    for (n, ch) in t.chars().enumerate().filter(|(_, ch)| *ch != ' ') {
                        c.cell(i.x + n as i32 * 8, y, ch, l.text, None, false);
                    }
                }
                '-' => c.fill(Rect::new(i.x, y + 8, i.w, 1), mix(l.well, l.text, 60)),
                _ => {
                    c.text(i.x, y, t, l.text);
                }
            }
        }
        let n = lines.len();
        c.set_clip(old);
        scroll_mark(c, Rect::new(r.right() - 12, r.y + 6, 7, r.h - 12), self.top as i32, self.rows as i32, n as i32, l);
    }

    fn at_spot(&self, x: i32, y: i32) -> Option<usize> {
        self.spots.iter().find(|s| s.1.contains(x, y)).map(|s| s.0)
    }
}

/// Lines as wide as `w`: 'h' a heading, 't' text, 'm' columns, '-' a rule.
fn prose(t: &str, w: i32) -> Vec<(char, String)> {
    let all: Vec<&str> = t.lines().collect();
    let rule = |s: &str| s.trim().chars().count() > 3 && s.trim().chars().all(|c| "─═━-=_▀▄".contains(c));
    let mut out: Vec<(char, String)> = vec![];
    for (i, s) in all.iter().enumerate() {
        let body = s.trim_end();
        let t = body.trim_start();
        if rule(t) {
            // (under a heading it only says that this is one)
            if !out.last().is_some_and(|o| o.0 == 'h') {
                out.push(('-', String::new()));
            }
            continue;
        }
        let head = all.get(i + 1).is_some_and(|n| rule(n)) || (t.len() > 3 && t.len() < 50 && !t.chars().any(char::is_lowercase) && t.chars().filter(|c| c.is_alphabetic()).count() > 3);
        let columns = t.contains("   ") || t.chars().any(|c| ('\u{2500}'..'\u{25a0}').contains(&c));
        if head {
            let t = if t.chars().any(char::is_lowercase) { t.to_string() } else { t.split_whitespace().collect::<Vec<_>>().join(" ") };
            out.push(('h', t));
        } else if columns {
            let most = (w / 8).max(10) as usize;
            let v: Vec<char> = body.chars().collect();
            v.chunks(most).for_each(|p| out.push(('m', p.iter().collect())));
        } else if t.is_empty() {
            out.push(('t', String::new()));
        } else {
            crate::gfx::wrap(t, w).into_iter().for_each(|p| out.push(('t', p)));
        }
    }
    while out.first().is_some_and(|o| o.0 != 'h' && o.1.trim().is_empty()) {
        out.remove(0);
    }
    out
}
