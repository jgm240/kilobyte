// (Part of desk.rs.) What goes on around the windows: the living valley with its
// weather, animals that come and go, and the look inside.

/// Snow that lies on a window: since when, and where the window was then.
struct Snowed {
    since: Instant,
    at: (i32, i32, i32),
    deep: i32,
}

/// The living valley, as long as it is the wallpaper.
struct Valley {
    painted: Instant,
    air: living::Air,
    falling: Option<living::Falling>,
    next: Instant,
    asked: Option<Instant>,
    snow: HashMap<u32, Snowed>,
    /// Footprints on the ground: where, and when.
    prints: VecDeque<(i32, Instant)>,
}
const PRINTS: Duration = Duration::from_secs(45);

/// The look inside: what was seen, and before that.
struct Inside {
    since: Instant,
    /// It stays when the keys are let go.
    stays: bool,
    seen: crate::inside::Seen,
    all: HashMap<u32, crate::inside::Info>,
    desk: Option<crate::inside::Info>,
}

impl Desk {
    // --- the valley ----------------------------------------------------------------------------------
    /// Paint it as it is now, over all of the screen.
    fn paint_valley(&mut self) {
        let own = self.settings.get("living_sky", "auto");
        let m = living::Moment::now();
        let air = living::Air::now(&m, &own);
        let (w, h) = self.size;
        if self.settings.get("detail", "pixels") == "fine" {
            // (that takes a moment: aside, and the one of pixels until then)
            if self.valley.is_none() || (self.wall.w, self.wall.h) != (w, h) {
                self.wall = living::paint(w, h, &m, &air);
            }
            let (tx, n) = (self.jobs.0.clone(), self.scale);
            std::thread::spawn(move || tx.send(Job::Valley(crate::valley::paint(w * n, h * n, &m, &air))));
        } else {
            self.wall = living::paint(w, h, &m, &air);
            self.fine_wall = Some(None);
        }
        let now = Instant::now();
        let falling = |a: &living::Air| living::Falling::new(a.sky, w, h);
        match &mut self.valley {
            Some(v) => {
                if v.air.sky != air.sky {
                    v.falling = falling(&air);
                }
                (v.air, v.painted) = (air, now);
            }
            None => self.valley = Some(Valley { painted: now, air, falling: falling(&air), next: now, asked: None, snow: HashMap::new(), prints: VecDeque::new() }),
        }
    }
    /// It is painted.
    fn fine_valley(&mut self, fine: Canvas) {
        let (n, w, h) = (self.scale, self.size.0, self.size.1);
        // (something else may have been chosen, or the screen changed)
        if self.valley.is_none() || self.settings.get("detail", "pixels") != "fine" || (fine.w, fine.h) != (w * n, h * n) {
            return;
        }
        self.wall = Desk::smaller(&fine, w, h, n);
        self.fine_wall = Some(Some(fine));
        self.hurt_all();
    }
    fn valley_tick(&mut self) {
        let now = Instant::now();
        let Some(v) = &mut self.valley else { return };
        // the sky moves on, and now and then it asks what the weather is
        if v.painted.elapsed() > Duration::from_secs(120) {
            if self.kilobyte && v.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(1800)) && kilobyte_setting("tiles-off").is_none() && self.settings.get("living_sky", "auto") == "auto" {
                v.asked = Some(now);
                let _ = sys::quiet(&[&format!("{}/kb-tiles", LIB), "refresh"], &[]).map(sys::forget);
            }
            self.paint_valley();
            return self.hurt_all();
        }
        if now < v.next {
            return;
        }
        let covered = { let a = self.world().a; self.windows.iter().any(|w| self.visible(w) && w.rect.and(a) == a) };
        let away = self.last_input.elapsed() > Duration::from_secs(240);
        let Some(v) = &mut self.valley else { return };
        let snows = v.falling.is_some() && v.air.sky == more::Sky::Snow;
        v.next = now + Duration::from_millis(if covered || away { 1000 } else if snows { 90 } else { 60 });
        if let Some(f) = v.falling.as_mut().filter(|_| !covered && !away) {
            let r = f.fall();
            // (each drop for itself: together they would be the whole screen)
            let all = Rect::new(0, 0, self.size.0, self.size.1);
            self.damage.extend(r.into_iter().map(|r| r.and(all)).filter(|r| !r.empty()));
        }
        // snow lies down on what does not move
        let white = v.air.white > 0.0;
        let mut hurt = vec![];
        let there: Vec<(u32, Rect)> = self.windows.iter().filter(|w| !w.minimised && w.space == self.space).map(|w| (w.id, w.rect)).collect();
        v.snow.retain(|id, _| there.iter().any(|t| t.0 == *id));
        for (id, r) in there {
            let at = (r.x, r.y, r.w);
            let s = v.snow.entry(id).or_insert(Snowed { since: now, at, deep: 0 });
            if s.at != at {
                *s = Snowed { since: now, at, deep: 0 };
            }
            let deep = if !white { 0 } else if snows { (s.since.elapsed().as_secs() / 14).min(10) as i32 } else { (s.since.elapsed().as_secs() / 30).min(4) as i32 };
            if deep != s.deep {
                s.deep = deep;
                hurt.push(Rect::new(r.x - 2, r.y - 14, r.w + 4, 22));
            }
        }
        if !white {
            v.prints.clear();
        }
        while v.prints.front().is_some_and(|p| p.1.elapsed() > PRINTS) {
            v.prints.pop_front();
        }
        hurt.into_iter().for_each(|r| self.hurt(r));
    }
    /// An animal walks through the snow.
    fn step_in_snow(&mut self, i: usize) {
        let Some(at) = self.pets[i].treads() else { return };
        let Some(v) = self.valley.as_mut().filter(|v| v.air.white > 0.0) else { return };
        if v.prints.iter().rev().take(4).all(|p| (p.0 - at).abs() > 9) {
            v.prints.push_back((at, Instant::now()));
            if v.prints.len() > 160 {
                v.prints.pop_front();
            }
        }
    }
    fn draw_prints(&self, c: &mut Canvas) {
        let Some(v) = &self.valley else { return };
        let y = self.work().bottom();
        for (i, (x, t)) in v.prints.iter().enumerate() {
            let a = 150.0f32 * (1.0f32 - t.elapsed().as_secs_f32() / PRINTS.as_secs_f32()).max(0.0);
            c.shade(Rect::new(*x, y - 4 + (i as i32 % 2) * 2, 4, 2), 0x3a4a78, a as u32);
        }
    }
    fn snow_on(&self, id: u32) -> i32 {
        self.valley.as_ref().and_then(|v| v.snow.get(&id)).map_or(0, |s| s.deep)
    }

    // --- visits ------------------------------------------------------------------------------------------
    fn visits(&mut self) {
        for n in visit::news() {
            match n {
                visit::News::Guest(id, from, who, t, note, file) => {
                    let Some(p) = Pet::guest(&t, &self.settings, pets::Guest { visit: id, from, who: who.clone(), file: file.clone(), until: Instant::now() + Duration::from_secs(240), strokes: 0, treats: 0 }) else { continue };
                    self.pets.push(p);
                    let i = self.pets.len() - 1;
                    self.pets[i].tell(&if note.is_empty() { format!("Hello! I am {}, from {}.", t.name, who) } else { format!("{} says: {}", who, note) });
                    if let Some(f) = file {
                        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        self.note_with(&format!("{} from {}", t.name, who), &format!("It brought you {}. Take only what you expect, and from people you know.", fit(&name, 200)), 60, Some(("Take it".into(), Do::Take(f))));
                    }
                }
                visit::News::Left(id, who) => {
                    if let Some(p) = self.pets.iter_mut().find(|p| p.guest.is_none()) {
                        let name = p.name.clone();
                        p.leave(Some(id));
                        self.note("On its way", &format!("{} is going to {}. It comes back by itself.", name, who), 8);
                    }
                }
                visit::News::Home(id, who, strokes, treats) => {
                    if let Some(p) = self.pets.iter_mut().find(|p| p.out.as_ref().is_some_and(|o| o.0 == id)) {
                        let times = |n: i64| match n { 1 => "once".to_string(), 2 => "twice".into(), n => format!("{} times", n) };
                        let t = match (strokes, treats) { (0, 0) => "It was nice there.".to_string(), (s, 0) => format!("I was stroked {}!", times(s)), (0, t) => format!("I got something to eat, {}!", times(t)), (s, t) => format!("I was stroked {} and fed {}!", times(s), times(t)) };
                        p.come_home();
                        p.tell(&format!("I am back from {}. {}", who, t));
                    }
                }
                visit::News::Failed(t) => self.note("Pet visits", &t, 8),
            }
        }
        // who wants to go, goes; who was away too long is simply back
        for p in self.pets.iter_mut() {
            if p.guest.as_ref().is_some_and(|g| g.until < Instant::now()) {
                p.leave(None);
            }
            if p.out.as_ref().is_some_and(|o| o.1.elapsed() > Duration::from_secs(420)) {
                p.come_home();
                p.tell("I am back! It was a long way.");
            }
        }
        let gone: Vec<usize> = (0..self.pets.len()).rev().filter(|i| self.pets[*i].gone && self.pets[*i].guest.is_some()).collect();
        for i in gone {
            let p = self.pets.remove(i);
            self.hurt(p.room());
            if let Some(g) = p.guest {
                visit::back(&g.from, &g.visit, g.strokes, g.treats);
                if let Some(f) = g.file {
                    visit::refuse(&f);
                }
            }
        }
        visit::guests(self.pets.iter().filter(|p| p.guest.is_some()).count());
    }
    /// Its own animals anew (a setting changed); guests stay.
    fn new_pets(&mut self) {
        let guests: Vec<Pet> = self.pets.drain(..).filter(|p| p.guest.is_some()).collect();
        self.pets = pets::of(&self.settings);
        self.pets.extend(guests);
        if self.kilobyte && self.settings.get("pet_visits", "0") == "1" && self.settings.get("cat", "0") == "1" { visit::start() } else { visit::stop() }
        self.hurt_all();
    }

    // --- see inside -----------------------------------------------------------------------------------------
    fn look_inside(&mut self) {
        if self.inside.take().is_none() {
            let seen = crate::inside::see();
            self.inside = Some(Inside { since: Instant::now(), stays: false, seen, all: HashMap::new(), desk: None });
            self.fill_inside(None);
        }
        self.hurt_all();
    }
    /// Which process a window is; none: the desktop draws it itself.
    fn process_of(&self, w: &Window) -> Option<u32> {
        match &w.body {
            Body::Term(t) => t.pty.as_ref().map(|p| p.child.id()),
            Body::Native(n) => n.process(),
        }
    }
    fn fill_inside(&mut self, before: Option<crate::inside::Seen>) {
        let Some(mut i) = self.inside.take() else { return };
        i.all = self.windows.iter().filter(|w| self.visible(w)).filter_map(|w| Some((w.id, i.seen.info(self.process_of(w)?, before.as_ref(), false)?))).collect();
        i.desk = i.seen.info(std::process::id(), before.as_ref(), true);
        self.inside = Some(i);
    }
    fn inside_tick(&mut self) {
        if self.inside.as_ref().is_some_and(|i| i.since.elapsed() > Duration::from_millis(900)) {
            if let Some(i) = &mut self.inside {
                i.since = Instant::now();
                let old = std::mem::replace(&mut i.seen, crate::inside::see());
                self.fill_inside(Some(old));
                self.hurt_all();
            }
        }
    }
    /// Over one window, right after it was drawn: what lies on it covers this, too.
    fn draw_inside(i: &Inside, w: &Window, c: &mut Canvas) {
        const GREEN: Color = 0x7dffb0;
        let old = c.clip();
        let r = w.rect;
        if !r.hits(old) {
            return;
        }
        c.shade(r, 0x04100a, 205);
        for y in (r.y + 34..r.bottom()).step_by(4) {
            c.shade(Rect::new(r.x, y, r.w, 1), GREEN, 14);
        }
        c.frame(r, 2, GREEN);
        c.push_clip(r.inset(8));
        let mut lines: Vec<(String, String)> = vec![];
        match i.all.get(&w.id) {
            Some(n) => {
                lines.push(("Program".into(), format!("{}  (number {}{})", n.name, n.pid, if n.many > 1 { format!(", {} processes", n.many) } else { String::new() })));
                lines.push(("Memory".into(), kilobytes(n.memory)));
                lines.push(("Processor".into(), format!("{} %", n.busy)));
                lines.push(("Network".into(), match n.talks { 0 => "silent".into(), 1 => "1 connection".into(), k => format!("{} connections", k) }));
                lines.push(("Started as".into(), n.command.clone()));
                let h = home().display().to_string();
                for (k, f) in n.files.iter().take(6).enumerate() {
                    lines.push((if k == 0 { "Has open" } else { "" }.into(), f.replacen(&h, "~", 1)));
                }
                if n.files.is_empty() {
                    lines.push(("Has open".into(), "no files".into()));
                }
            }
            None => {
                lines.push(("Program".into(), "part of the desktop itself".into()));
                lines.push(("Its name".into(), w.app.clone()));
                if let Some(p) = match &w.body { Body::Native(n) => n.shows(), _ => None } {
                    lines.push(("Shows".into(), p.display().to_string()));
                }
            }
        }
        crate::words::raw(|| c.text_big(r.x + 16, r.y + 14, &w.title, 0xffffff, if r.w > 380 { 2 } else { 1 }));
        for (k, (a, b)) in lines.iter().enumerate() {
            let y = r.y + 58 + 19 * k as i32;
            c.text(r.x + 16, y, a, mix(GREEN, 0x04100a, 90));
            c.text_fit(r.x + 100, y, r.w - 116, b, GREEN);
        }
        c.set_clip(old);
    }
    fn draw_inside_all(&self, c: &mut Canvas, l: &Look) {
        const GREEN: Color = 0x7dffb0;
        let Some(i) = &self.inside else { return };
        // the computer as a whole
        if let Some(n) = &i.desk {
            let a = self.work();
            let t = [format!("This desktop: {}, {} % busy", kilobytes(n.memory), n.busy), format!("{} processes on this computer", i.seen.count()), "Any key puts this away".into()];
            let r = Rect::new(a.right() - 280, a.y + 12, 268, 72);
            c.chip_line(r, GREEN, mix(l.line, 0x04100a, 200));
            t.iter().enumerate().for_each(|(k, t)| { c.text(r.x + 14, r.y + 9 + 19 * k as i32, t, if k == 2 { mix(GREEN, 0x04100a, 90) } else { GREEN }); });
        }
    }
}
fn kilobytes(kb: u64) -> String {
    if kb > 1 << 20 { format!("{:.1} GB", kb as f32 / 1048576.0) } else { format!("{} MB", (kb + 512) / 1024) }
}
