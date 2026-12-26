// (Part of desk.rs.) Windows of X programs, when the desktop runs on an X
// server: they are windows like all others here.

/// A program that was started and has not shown a window yet.
struct Awaited {
    child: std::process::Child,
    app: String,
    name: String,
    since: Instant,
    told: bool,
    /// It has shown a window.
    shown: bool,
}

/// A window with round corners as rectangles: its middle, and the lines above
/// and below that.
fn rounded(r: Rect, by: i32) -> Vec<Rect> {
    let by = by.min(r.h / 2).max(0);
    let mut v = vec![Rect::new(r.x, r.y + by, r.w, r.h - 2 * by)];
    for i in 0..by {
        let k = by - i;
        let cut = by - ((by * by - k * k).max(0) as f32).sqrt() as i32;
        v.extend([r.y + i, r.bottom() - 1 - i].map(|y| Rect::new(r.x + cut, y, r.w - 2 * cut, 1)));
    }
    v.retain(|r| !r.empty());
    v
}

impl Desk {
    /// A program there shows a window.
    pub fn x_new(&mut self, mut info: Info) {
        if self.x_window(info.id).is_some() {
            return;
        }
        if info.app.is_empty() {
            info.app = format!("Apt:{}", info.class.to_lowercase());
        }
        self.awaited.iter_mut().filter(|a| a.app == info.app).for_each(|a| a.shown = true);
        let a = self.work();
        let (w, h) = if info.bare { (info.size.0 + 2, info.size.1 + 2) } else { outer(info.size.0, info.size.1) };
        let mut r = self.spot(w.min(a.w), h.min(a.h));
        (r.w, r.h) = (w.min(a.w), h.min(a.h));
        // a dialog lies over the one it belongs to
        if let Some(o) = self.x_window(info.owner).and_then(|id| self.win(id)).map(|w| w.rect) {
            r.x = (o.x + (o.w - r.w) / 2).clamp(a.x, (a.right() - r.w).max(a.x));
            r.y = (o.y + (o.h - r.h) / 2).clamp(a.y, (a.bottom() - r.h).max(a.y));
        }
        let (app, large) = (info.app.clone(), info.large);
        let g = Guest::new(info);
        let id = self.add(&app, g.title(), r, Body::Native(Box::new(g)));
        if large {
            self.maximise(id);
        }
    }
    fn x_window(&self, x: Id) -> Option<u32> {
        // (a window's own numbers and those of X are not the same)
        self.windows.iter().find(|w| matches!(&w.body, Body::Native(n) if x != 0 && n.x_id() == x)).map(|w| w.id)
    }
    fn guest(&mut self, x: Id) -> Option<&mut Guest> {
        let id = self.x_window(x)?;
        self.win(id)?.native()?.guest()
    }
    pub fn x_gone(&mut self, x: Id) {
        if let Some(id) = self.x_window(x) {
            self.close(id);
        }
    }
    /// Its title, its icon or what it can do is another now.
    pub fn x_change(&mut self, x: Id, f: impl FnOnce(&mut Info)) {
        let Some(id) = self.x_window(x) else { return };
        if let Some(g) = self.guest(x) {
            g.change(f);
            let t = g.title();
            if let Some(w) = self.win(id) {
                w.title = t;
            }
            self.hurt_window(id);
            self.hurt_rail();
        }
    }
    /// It wants another size.
    pub fn x_size(&mut self, x: Id, w: i32, h: i32) {
        let Some(id) = self.x_window(x) else { return };
        let a = self.work();
        if let Some(k) = self.win(id).filter(|k| k.restore.is_none()) {
            let old = k.with_shadow();
            let bare = matches!(&k.body, Body::Native(n) if n.bare());
            let (w, h) = if bare { (w + 2, h + 2) } else { outer(w, h) };
            let r = Rect::new(k.rect.x.min(a.right() - w).max(a.x), k.rect.y.min(a.bottom() - h).max(a.y), w.min(a.w), h.min(a.h));
            k.place(r);
            let new = k.with_shadow();
            self.hurt(old.or(new));
        }
    }
    pub fn x_full(&mut self, x: Id, on: bool) {
        if let Some(g) = self.guest(x) {
            g.info.full = on;
        }
        self.hurt_all();
    }
    pub fn x_large(&mut self, x: Id, on: Option<bool>) {
        if let Some(id) = self.x_window(x) {
            if on.is_none_or(|on| self.win(id).is_some_and(|w| w.restore.is_some() != on)) {
                self.maximise(id);
            }
        }
    }
    pub fn x_small(&mut self, x: Id) {
        if let Some(id) = self.x_window(x) {
            self.act(Do::Minimise(id));
        }
    }
    /// Somebody clicked it, or it asks to be in front.
    pub fn x_front(&mut self, x: Id) {
        if self.pop.is_some() {
            self.end_pop();
        }
        self.last_input = Instant::now();
        if let Some(id) = self.x_window(x) {
            if self.focus != Some(id) {
                self.set_focus(Some(id));
            }
        }
    }
    /// A program with a title of its own: it is dragged by that (`edges` 0), or
    /// made larger at an edge.
    pub fn x_drag(&mut self, x: Id, edges: u8, at: (i32, i32)) {
        let Some(id) = self.x_window(x) else { return };
        self.x_front(x);
        self.pointer = at;
        let Some(r) = self.win(id).map(|w| w.rect) else { return };
        self.drag = Some(if edges == 0 { Drag::Move { id, dx: at.0 - r.x, dy: at.1 - r.y, from: at, started: false } } else { Drag::Size { id, edges, start: r, at } });
    }
    /// Somebody types or moves the mouse in a program of theirs.
    pub fn x_awake(&mut self) {
        self.last_input = Instant::now();
    }

    /// Where all of them are now, and what of them can be seen.
    pub fn x_plan(&mut self) -> Plan {
        let hidden = self.saver.is_some() || self.lock.is_some() || self.inside.is_some() || self.frozen.is_some();
        let all = self.all();
        // what the desktop draws over its windows
        let mut over: Vec<Rect> = self.pop_rect().into_iter().chain(self.note_rects()).collect();
        let mut bare = over.clone();
        over.extend(self.tip_rect());
        over.push(self.rail_box());
        if let Some(Drag::Icon { started: true, .. }) = self.drag {
            over.push(Rect::new(self.pointer.0 - 16, self.pointer.1 - 16, 32, 32));
        }
        let space = self.space;
        let round = crate::gfx::radius();
        let mut plan = Plan { work: self.work(), ..Plan::default() };
        // (whose dialogs the windows seen so far are; 0: nobody's)
        let mut above: Vec<Id> = vec![];
        for w in self.windows.iter_mut().rev() {
            let shown = !hidden && !w.minimised && w.space == space;
            let (inside, rect) = (w.inside(), w.rect);
            let Some(g) = w.native().and_then(|n| n.guest()) else {
                if shown {
                    over.extend(rounded(rect, round));
                    bare.extend(rounded(rect, round));
                    above.push(0);
                }
                continue;
            };
            plan.tells.append(&mut g.tells);
            // (all of the screen, unless something else is in front of it)
            let full = g.info.full && above.iter().all(|o| *o == g.info.id);
            let at = if full { all } else { inside };
            let mut seen = vec![];
            if shown {
                let holes = if full { &bare } else { &over };
                // (the lower corners of a window are round)
                let own = if full { vec![all] } else { rounded(rect, round).into_iter().map(|r| r.and(at).and(all)).filter(|r| !r.empty()).collect() };
                seen = own.into_iter().flat_map(|r| without(r, holes)).map(|r| r.shift(-at.x, -at.y)).collect();
                let mine = if full { vec![all] } else { rounded(rect, round) };
                over.extend(&mine);
                bare.extend(&mine);
                above.push(g.info.owner);
            }
            plan.spots.push(Spot { id: g.info.id, at, seen, full });
        }
        let front = self.focus.filter(|_| !hidden && self.pop.is_none());
        plan.focus = front.and_then(|id| self.win(id)).and_then(|w| w.native()).and_then(|n| n.guest()).map(|g| g.info.id);
        plan
    }

    // --- starting them ------------------------------------------------------------------------
    /// A program that opens windows of its own.
    fn run_x(&mut self, app: &str, name: &str, argv: &[String]) {
        let mut env = self.env(0);
        env.extend([("KB_APP".to_string(), app.to_string())]);
        let log = home().join(".cache/kilobyte-xwin.log");
        let _ = std::fs::create_dir_all(home().join(".cache"));
        if self.awaited.iter().all(|a| a.shown) {
            let _ = std::fs::write(&log, "");
        }
        match sys::tied(argv, &env, &["WAYLAND_DISPLAY", "KB_WIN", "KILOBYTE_DESK"], &log) {
            Ok(child) => self.awaited.push(Awaited { child, app: app.into(), name: name.into(), since: Instant::now(), told: false, shown: false }),
            Err(e) => self.note("Trash", &format!("{} did not start: {}", name, e), 10),
        }
    }
    /// A graphical program that belongs to one of the desktop's own: a window of
    /// the X server, or without one a window that has a server of its own.
    fn window_for(&mut self, app: &str, name: &str, argv: &[String]) {
        if self.on_x {
            return self.run_x(app, name, argv);
        }
        let mut g = crate::xapp::XApp::command(name, std::iter::once("env".to_string()).chain(self.env(0).into_iter().filter(|(k, _)| k.starts_with("KB_DESK")).map(|(k, v)| format!("{}={}", k, v))).chain(argv.iter().cloned()).collect());
        let (w, h) = g.size();
        let r = self.spot(w, h);
        let _ = g.tick();
        self.add(app, name.to_string(), r, Body::Native(Box::new(g)));
    }
    /// X programs that were typed into the Terminal, without an X server: each
    /// gets a window like those from the menus, as soon as it has one to show.
    fn gate_tick(&mut self) {
        for (s, pid) in self.gate.as_ref().map(|g| g.callers()).unwrap_or_default() {
            let group = sys::group(pid);
            let here = self.windows.iter_mut().filter_map(|w| w.native()).try_fold(s, |s, n| n.caller(group, s));
            let Some(s) = here else { continue };
            if let Some(s) = self.behind.iter_mut().try_fold(s, |s, a| a.caller(group, s)) {
                self.behind.push(crate::xapp::XApp::typed(&gate::name_of(pid), group, s));
            }
        }
        let mut i = 0;
        while i < self.behind.len() {
            let a = &mut self.behind[i];
            let _ = a.tick();
            if a.shows() {
                let g = self.behind.remove(i);
                let ((w, h), name) = (g.size(), g.title());
                let r = self.spot(w, h);
                self.add("mb:x", name, r, Body::Native(Box::new(g)));
            } else if a.over() {
                self.behind.remove(i);
            } else {
                i += 1;
            }
        }
    }
    fn browse(&mut self, page: Option<&Path>) {
        let argv = crate::xapp::browser_command(page);
        let open = self.windows.iter().any(|w| w.app == "mb:browser");
        match (open, page) {
            // (one that runs shows itself, or opens the page)
            (true, None) => {
                let id = self.windows.iter().rev().find(|w| w.app == "mb:browser").map(|w| w.id);
                self.set_focus(id);
            }
            _ => self.run_x("mb:browser", "Browser", &argv),
        }
    }
    /// Programs that take their time, and those that never showed anything.
    fn x_wait(&mut self) {
        let mut say = vec![];
        self.awaited.retain_mut(|a| {
            let t = a.since.elapsed();
            if let Ok(Some(s)) = a.child.try_wait() {
                // (some hand the work to one that runs already, and end well)
                if !s.success() && !a.shown && t < Duration::from_secs(20) {
                    say.push((true, a.name.clone()));
                }
                return false;
            }
            if t > Duration::from_millis(1800) && !a.told && !a.shown {
                a.told = true;
                say.push((false, a.name.clone()));
            }
            true
        });
        for (bad, name) in say {
            if !bad {
                self.note("One moment", &format!("{} is starting.", name), 5);
                continue;
            }
            let log = std::fs::read_to_string(home().join(".cache/kilobyte-xwin.log")).unwrap_or_default();
            let why = log.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("It did not say why.").to_string();
            self.note("Sorry", &format!("{} did not start. {}", name, fit(&why, 500)), 15);
        }
    }
}
