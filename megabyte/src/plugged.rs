// (Part of desk.rs.) Sticks and discs: they open by themselves, and can be
// taken out again without losing anything.

impl Desk {
    /// Look whether something came or went.
    fn watch_drives(&mut self) {
        if !self.kilobyte || self.drives_busy {
            return;
        }
        let sign = drives::sign();
        if sign == self.drives_sign {
            return;
        }
        self.drives_busy = true;
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || {
            // (the kernel needs a moment to read what is on it)
            std::thread::sleep(Duration::from_millis(700));
            let sign = drives::sign();
            let v = drives::ask(&["list"]).map(|t| drives::parse(&t)).unwrap_or_default();
            let _ = tx.send(Job::Drives(sign, v));
        });
    }

    fn new_drives(&mut self, sign: String, new: Vec<Drive>) {
        self.drives_busy = false;
        self.drives_sign = sign;
        let old = drives::now();
        drives::set(new.clone());
        let first = !std::mem::replace(&mut self.drives_seen, true);
        if new == old {
            return;
        }
        self.icons_seen = None;
        self.slow_next = Instant::now();
        self.hurt_all();
        if first {
            // (what was there at the start is not news)
            return;
        }
        // of a stick with several parts, the largest is the one that is meant
        let mut came: Vec<&Drive> = new.iter().filter(|d| !old.iter().any(|o| o.same(d))).collect();
        came.sort_by_key(|d| std::cmp::Reverse(d.bytes));
        let mut done: Vec<&str> = vec![];
        for d in came {
            if !done.contains(&d.whole()) {
                done.push(d.whole());
                self.drive_came(d.clone());
            }
        }
        let gone: Vec<Drive> = old.into_iter().filter(|o| !new.iter().any(|d| d.same(o))).collect();
        let mut told: Vec<String> = vec![];
        for d in gone {
            self.leave_folder(&d);
            if told.iter().any(|w| w == d.whole()) || new.iter().any(|n| n.whole() == d.whole()) {
                continue;
            }
            told.push(d.whole().into());
            if self.let_go_of.iter().any(|w| w == d.whole()) {
                self.let_go_of.retain(|w| w != d.whole());
                continue;
            }
            if d.is_disc() {
                continue;
            }
            tones::play("unplug");
            if d.folder.is_empty() {
                self.note("USB stick", &format!("{} was removed.", d.name), 6);
            } else {
                // (it was still open: its folder is a dead end now)
                let _ = sys::quiet(&["sudo", "-n", &format!("{}/kb-root", LIB), "usb", "gone"], &[]);
                self.note("USB stick", &format!("{} was pulled out while it was open. Next time press \"Take out\" first, so that nothing on it gets lost.", d.name), 14);
            }
        }
    }

    fn drive_came(&mut self, d: Drive) {
        let set = |s: &Desk, k: &str| s.settings.get(k, tune::usual(k));
        let how = set(self, if d.is_disc() { "disc" } else { "plug" });
        tones::play(if d.is_disc() { "disc" } else { "plug" });
        let title = if d.is_disc() { "Disc" } else { "USB stick" };
        match d.kind.as_str() {
            "blank" => return self.note(title, "An empty disc is in the drive.", 6),
            "locked" => return self.note(title, &format!("{} is encrypted. It can be opened in the Terminal (cryptsetup).", d.name), 12),
            _ => {}
        }
        // (nobody is there to see it, or perhaps the wrong person)
        let away = self.lock.is_some();
        match how.as_str() {
            "nothing" => {}
            "open" | "play" if !away => self.open_drive(&d.dev),
            _ => {
                let what = if d.kind == "audio" { "Play it" } else { "Open" };
                self.note_with(title, &format!("{} is there.", d.name), 25, Some((what.into(), Do::Start(format!("Drive:open:{}", d.dev)))));
            }
        }
    }

    /// Show what is on it, or play it.
    fn open_drive(&mut self, dev: &str) {
        let Some(d) = drives::now().into_iter().find(|d| d.dev == dev) else { return };
        if d.kind == "audio" {
            return self.open_native("mb:music", Some(Path::new(dev)));
        }
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || {
            let r = drives::ask(&["open", &d.dev]).map(|t| t.split_once('\t').map_or((t.clone(), String::new()), |(a, b)| (a.to_string(), b.to_string())));
            let _ = tx.send(Job::Opened(d, r));
        });
    }

    fn drive_opened(&mut self, d: Drive, r: Result<(String, String), String>) {
        let title = if d.is_disc() { "Disc" } else { "USB stick" };
        let (kind, folder) = match r {
            Ok(v) => v,
            Err(why) => {
                tones::play("error");
                return self.note(title, &format!("{} could not be opened. {}", d.name, why), 12);
            }
        };
        self.drives_sign.clear(); // (it is open now: look again)
        if kind == "film" {
            let argv = [format!("{}/apps/disc", LIB), "--play".into(), d.dev.clone()];
            self.open_term("Disc", &d.name, "L", &argv, None);
            return;
        }
        self.open_native("mb:files", Some(Path::new(&folder)));
        if !d.is_disc() {
            self.note_with(title, &format!("{} is open. Before you unplug it:", d.name), 15, Some(("Take out".into(), Do::Start(format!("Drive:eject:{}", d.dev)))));
        }
    }

    /// Everything here that is on it goes elsewhere.
    fn leave_folder(&mut self, d: &Drive) {
        let ids: Vec<u32> = self.windows.iter().map(|w| w.id).collect();
        for id in ids {
            let cd = self.win(id).is_some_and(|w| w.app == "mb:music") && d.kind == "audio";
            if let Some(n) = self.win(id).and_then(|w| w.native()) {
                if cd {
                    if n.shows().is_some_and(|p| p == Path::new(&d.dev)) {
                        self.close(id);
                    }
                } else if !d.folder.is_empty() {
                    n.leave(Path::new(&d.folder));
                }
            }
        }
        self.hurt_all();
    }

    fn eject_drive(&mut self, dev: &str) {
        let Some(d) = drives::now().into_iter().find(|d| d.dev == dev) else { return };
        // (all parts of a stick go at once)
        for p in drives::now().iter().filter(|p| p.whole() == d.whole()) {
            self.leave_folder(p);
        }
        let title = if d.is_disc() { "Disc" } else { "USB stick" };
        self.let_go_of.push(d.whole().into());
        if !d.is_disc() && !d.folder.is_empty() {
            self.note(title, "One moment: the last files are being written. Please do not unplug it yet.", 6);
        }
        let tx = self.jobs.0.clone();
        std::thread::spawn(move || {
            let r = drives::ask(&["eject", &d.dev]).map(|_| ());
            let _ = tx.send(Job::Ejected(d, r));
        });
    }

    fn drive_ejected(&mut self, d: Drive, r: Result<(), String>) {
        let title = if d.is_disc() { "Disc" } else { "USB stick" };
        self.drives_sign.clear();
        self.hurt(self.notes_rect());
        self.notes.retain(|n| n.title != title);
        match r {
            Ok(()) => {
                tones::play("unplug");
                if !d.is_disc() {
                    self.note(title, &format!("You can unplug {} now.", d.name), 10);
                }
            }
            Err(why) => {
                self.let_go_of.retain(|w| w != d.whole());
                tones::play("error");
                self.note(title, &format!("{} cannot be taken out yet. {}", d.name, why), 14);
            }
        }
    }
}
