// (Part of desk.rs.) The keys at the top of a Mac's keyboard, and the same keys
// of others: brightness, all windows at once, search, dictation, music.

/// Somebody speaks instead of typing.
enum Speak {
    /// The program that records, its file, since when.
    Listening(std::process::Child, PathBuf, Instant),
    /// What was said is being written down, for that window.
    Writing(Receiver<Result<String, String>>, Option<u32>),
    /// What it needs is being fetched: so many percent, and how it ended.
    Fetching(Receiver<Result<i32, String>>),
}
/// Nobody dictates longer than that without a break (it was forgotten).
const SPEAK_MOST: u64 = 180;

/// All windows, small, next to each other.
struct Overview {
    list: Vec<Small>,
    sel: usize,
}
struct Small {
    id: u32,
    /// Where its picture is, and the whole place for it.
    at: Rect,
    cell: Rect,
    pic: Canvas,
    /// "Desktop 2", "put away"
    word: String,
}

/// Is this one of Apple's own computers with their own chip?
pub fn is_mac() -> bool {
    static MAC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *MAC.get_or_init(|| Path::new("/etc/kilobyte/apple").exists())
}

/// The notch at the top of a Mac's screen, when the kernel shows those rows
/// (appledrm.show_notch=1; otherwise they are not part of the screen at all):
/// its width as a part of the screen's, and its height in the screen's pixels.
fn mac_notch() -> Option<(f32, i32)> {
    static N: std::sync::OnceLock<Option<(f32, i32)>> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        let shown = std::fs::read_to_string("/sys/module/appledrm/parameters/show_notch").is_ok_and(|t| matches!(t.trim(), "Y" | "1"));
        if !is_mac() || !shown {
            return None;
        }
        // its height, as the device tree says it (the kernel hides as much)
        let high = device_tree("/proc/device-tree", "apple,notch-height", 3)
            .and_then(|b| Some(u32::from_be_bytes(b.get(..4)?.try_into().ok()?) as i32))
            .filter(|h| (16..=200).contains(h))
            .unwrap_or(64);
        // and its width: measured in macOS on a MacBook Air (M2, 13 inch), 312
        // of 2560 pixels; on the others it is a little more
        let model = String::from_utf8_lossy(&std::fs::read("/proc/device-tree/compatible").unwrap_or_default()).into_owned();
        Some((if model.contains("j413") { 312.0 / 2560.0 } else { 0.14 }, high))
    })
}
fn device_tree(dir: &str, name: &str, deep: u32) -> Option<Vec<u8>> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        if e.file_name() == name {
            return std::fs::read(e.path()).ok();
        }
        if deep > 0 && e.file_type().is_ok_and(|t| t.is_dir()) {
            if let Some(v) = device_tree(&e.path().to_string_lossy(), name, deep - 1) {
                return Some(v);
            }
        }
    }
    None
}

/// Places for pictures of windows of these sizes, as large as they can be.
fn arrange(sizes: &[(i32, i32)], a: Rect) -> Vec<(Rect, Rect)> {
    const EDGE: i32 = 14;
    const WORDS: i32 = 30;
    let n = sizes.len() as i32;
    let grid = |cols: i32| {
        let rows = (n + cols - 1) / cols;
        let (w, h) = (a.w / cols, a.h / rows);
        let room = ((w - 2 * EDGE).max(8), (h - 2 * EDGE - WORDS).max(8));
        let v: Vec<(Rect, Rect)> = sizes
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let i = i as i32;
                // (a last row that is not full is in the middle)
                let here = if i / cols == rows - 1 { n - (rows - 1) * cols } else { cols };
                let cell = Rect::new(a.x + (a.w - here * w) / 2 + i % cols * w, a.y + i / cols * h, w, h);
                let by = (room.0 as f32 / s.0.max(1) as f32).min(room.1 as f32 / s.1.max(1) as f32).min(0.8);
                let (pw, ph) = (((s.0 as f32 * by) as i32).max(4), ((s.1 as f32 * by) as i32).max(4));
                (Rect::new(cell.x + (w - pw) / 2, cell.y + EDGE + (room.1 - ph) / 2, pw, ph), cell)
            })
            .collect();
        let size: i64 = v.iter().map(|(r, _)| r.w as i64 * r.h as i64).sum();
        (size, v)
    };
    (1..=n.max(1)).map(grid).max_by_key(|g| g.0).map_or(vec![], |g| g.1)
}

impl Desk {
    /// One of these keys. False: it is not for the desktop just now.
    fn extra_key(&mut self, e: Extra, again: bool) {
        match e {
            Extra::Dimmer => self.shine(-1),
            Extra::Brighter => self.shine(1),
            Extra::KeysDimmer => self.key_light(-1),
            Extra::KeysBrighter => self.key_light(1),
            _ if again => {}
            Extra::Windows => self.show_windows(),
            Extra::Search => self.toggle_launcher(),
            Extra::Speak => self.dictate(),
            // (on other computers this key sends them to sleep, and not we do that)
            Extra::Quiet if !is_mac() => {}
            Extra::Quiet => {
                let on = !self.set_on("quiet");
                self.change("quiet", if on { "1" } else { "0" });
                self.tell("Do not disturb", if on { "On: only what is important is told." } else { "Off" });
            }
            Extra::Before | Extra::Play | Extra::Next => self.media(e),
        }
    }
    /// On a Mac the key with the moon (F6) is Do not disturb, and the kernel
    /// calls it the sleep key: while the desktop runs, it is ours, so that the
    /// computer does not go to sleep as well. (systemd-inhibit lets go when the
    /// desktop ends; /etc/systemd/logind.conf.d/kilobyte-apple.conf does the
    /// same from the next start on.)
    fn hold_moon_key(&mut self) {
        if !self.kilobyte || !is_mac() {
            return;
        }
        let argv: Vec<String> = ["systemd-inhibit", "--what=handle-suspend-key", "--who=Megabyte", "--why=The moon key is Do not disturb", "--mode=block", "sleep", "infinity"].map(String::from).to_vec();
        let log = home().join(".cache/megabyte-inhibit.log");
        let _ = std::fs::create_dir_all(home().join(".cache"));
        let _ = sys::tied(&argv, &[], &[], &log);
    }
    /// Nobody used it for "screen_off" minutes: lock it (if wanted) and
    /// switch the screen off. Not while a film plays in a window here.
    fn screen_off(&mut self) {
        let minutes = self.setting("screen_off").max(0) as u64;
        if minutes == 0 || self.asleep || self.last_input.elapsed() < Duration::from_secs(minutes * 60) {
            return;
        }
        let film = self.windows.iter().any(|w| self.visible(w) && match &w.body {
            Body::Term(t) => t.pix.is_some(),
            Body::Native(n) => n.lively() && n.plays() == Some(true),
        });
        if film {
            return;
        }
        if self.set_on("screen_off_lock") && self.lock.is_none() {
            self.saver = None;
            self.lock(None);
        }
        self.saver = None;
        self.asleep = true;
        // (dark already: the brightness keys did it, and it stays so)
        if !self.dark {
            self.wants.push(Want::Dark(true));
        }
    }

    /// A short message about something that was just done: the newest replaces the one before.
    fn tell(&mut self, title: &str, text: &str) {
        self.hurt(self.notes_rect());
        self.notes.retain(|n| n.title != title);
        self.note(title, text, 2);
    }

    // --- light -------------------------------------------------------------------------------
    /// The darkest step is off: the screen is switched off, as on a Mac, and
    /// whatever plays goes on. Only "brighter" switches it on again (other keys
    /// and the mouse go to the programs, as always).
    fn shine(&mut self, by: i32) {
        if self.dark {
            if by > 0 {
                self.dark = false;
                self.wants.push(Want::Dark(false));
                self.light_at = Some((3, Instant::now()));
                self.wish_light("light", 3);
                self.tell("Brightness", "3%");
            }
            return;
        }
        let Some(now) = self.light_at.filter(|l| l.1.elapsed() < Duration::from_secs(3)).map(|l| l.0).or_else(tune::light) else { return };
        // (small steps where it is dark: there one sees them)
        let step = if now + by.min(0) < 15 { 3 } else { 6 };
        let to = (now + by * step).clamp(0, 100);
        if by < 0 && to < 3 {
            self.dark = true;
            self.light_at = Some((0, Instant::now()));
            self.wish_light("light", 0);
            self.wants.push(Want::Dark(true));
            return;
        }
        self.light_at = Some((to, Instant::now()));
        self.wish_light("light", to);
        self.tell("Brightness", &format!("{}%", to));
    }
    fn key_light(&mut self, by: i32) {
        let Some(now) = self.keys_at.filter(|l| l.1.elapsed() < Duration::from_secs(3)).map(|l| l.0).or_else(tune::key_light) else { return };
        let to = (now + by * 10).clamp(0, 100);
        self.keys_at = Some((to, Instant::now()));
        self.wish_light("keylight", to);
        self.tell("Keyboard light", &format!("{}%", to));
    }
    /// One after the other: a held key asks faster than the system does it.
    fn wish_light(&mut self, what: &'static str, to: i32) {
        self.light_wish.retain(|w| w.0 != what);
        self.light_wish.push((what, to));
        self.light_tick();
    }
    fn light_tick(&mut self) {
        if let Some(c) = &mut self.light_job {
            if matches!(c.try_wait(), Ok(None)) {
                return;
            }
            self.light_job = None;
        }
        if !self.light_wish.is_empty() {
            let (what, to) = self.light_wish.remove(0);
            self.light_job = sys::quiet(&["sudo", "-n", &format!("{}/kb-root", LIB), what, &to.to_string()], &[]).ok();
        }
    }

    // --- music -------------------------------------------------------------------------------
    /// For what plays now, or was played last.
    fn media(&mut self, e: Extra) {
        let ids: Vec<u32> = self.windows.iter().rev().map(|w| w.id).collect();
        for runs in [true, false] {
            for id in &ids {
                let Some(w) = self.win(*id) else { continue };
                if let Some(n) = w.native().filter(|n| n.plays() == Some(runs)) {
                    n.media(e);
                    self.hurt_window(*id);
                    return self.native_asks(*id);
                }
                // (a film: its program knows the space bar)
                if let Some(t) = w.term().filter(|t| runs && t.pix.is_some()) {
                    if e == Extra::Play {
                        t.send(b" ");
                    }
                    return;
                }
            }
            // the Browser and others say on the message bus what they play
            if self.kilobyte && self.others_play(runs) {
                let w = match e { Extra::Before => "previous", Extra::Next => "next", _ => "play-pause" };
                let _ = sys::quiet(&["playerctl", w], &[]);
                return;
            }
        }
        if e == Extra::Play {
            self.start("mb:music");
            if let Some(n) = self.focused().and_then(|w| w.native()).filter(|n| n.plays().is_some()) {
                n.media(e);
            }
        }
    }
    fn others_play(&self, runs: bool) -> bool {
        let o = Command::new("timeout").args(["1", "playerctl", "status"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
        o.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == if runs { "Playing" } else { "Paused" })
    }

    // --- all windows -------------------------------------------------------------------------
    fn show_windows(&mut self) {
        if matches!(self.pop, Some(Pop::Windows(_))) {
            return self.end_windows();
        }
        if self.windows.is_empty() {
            return self.tell("Windows", "No window is open.");
        }
        self.end_pop();
        // (what programs of the X server show is only on the screen itself)
        if self.on_x && self.windows.iter().any(|w| self.visible(w) && matches!(&w.body, Body::Native(n) if n.x_id() != 0)) {
            return self.wants.push(Want::Look(Shoot::Windows));
        }
        self.windows_seen(None);
    }
    /// `real`: the screen as it is.
    fn windows_seen(&mut self, real: Option<&Canvas>) {
        // those here first, the one in front before all others
        let mut order: Vec<usize> = (0..self.windows.len()).rev().collect();
        order.sort_by_key(|i| (self.windows[*i].space != self.space, self.windows[*i].space));
        let sizes: Vec<(i32, i32)> = order.iter().map(|i| (self.windows[*i].rect.w, self.windows[*i].rect.h)).collect();
        let (l, theme, space, (sw, sh)) = (self.look, self.theme, self.space, self.size);
        let mut list = vec![];
        for (i, (at, cell)) in order.iter().zip(arrange(&sizes, self.work().inset(10))) {
            // may its picture be taken from the screen? Not if something is before it.
            let inside = self.windows[*i].inside();
            let free = self.visible(&self.windows[*i]) && inside.and(self.all()) == inside && !self.windows[i + 1..].iter().any(|w| !w.minimised && w.space == space && w.rect.hits(inside));
            let w = &mut self.windows[*i];
            let r = w.rect;
            let mut c = Canvas::new(r.w, r.h);
            w.rect = Rect::new(0, 0, r.w, r.h);
            w.draw(&mut c, &l, &theme, true, None);
            let inner = w.inside();
            let guest = matches!(&w.body, Body::Native(n) if n.x_id() != 0);
            if guest && !(free && real.is_some()) {
                c.fill(inner, l.well);
                let n = (inner.w.min(inner.h) / 40).clamp(1, 6);
                w.icon(&mut c, inner.x + (inner.w - 16 * n) / 2, inner.y + (inner.h - 16 * n) / 2, n);
            }
            w.rect = r;
            let mut pic = sized(&c, at.w, at.h);
            if let Some(real) = real.filter(|_| guest && free) {
                // (from the desktop's pixels to the screen's)
                let (x, y) = (inside.x * real.w / sw, inside.y * real.h / sh);
                let part = cut_out(real, Rect::new(x, y, inside.right() * real.w / sw - x, inside.bottom() * real.h / sh - y));
                let to = |v: i32| v * at.w / r.w.max(1);
                let (pw, ph) = ((at.w - 2 * to(inner.x)).max(1), (at.h - to(inner.y) - to(1)).max(1));
                pic.blit(&sized(&part, pw, ph).px, pw, ph, to(inner.x), to(inner.y));
            }
            let word = if w.space != space { format!("Desktop {}", w.space + 1) } else if w.minimised { "put away".into() } else { String::new() };
            list.push(Small { id: w.id, at, cell, pic, word });
        }
        // (the one before: F3 and Enter change between two)
        self.show_pop(Pop::Windows(Overview { sel: usize::from(self.focus.is_some() && list.len() > 1), list }));
        self.hurt_all();
    }
    fn end_windows(&mut self) {
        self.end_pop();
        self.hurt_all();
    }
    fn choose_window(&mut self, i: usize) {
        let Some(Pop::Windows(o)) = &self.pop else { return };
        let id = o.list.get(i).map(|s| s.id);
        self.end_windows();
        if let Some(id) = id.filter(|id| self.index(*id).is_some()) {
            self.act(Do::Focus(id));
        }
    }
    fn windows_key(&mut self, k: &Key) {
        let Some(Pop::Windows(o)) = &mut self.pop else { return };
        let n = o.list.len();
        let cols = o.list.iter().filter(|s| s.cell.y == o.list[0].cell.y).count().max(1);
        o.sel = match k.sym {
            Sym::Left => (o.sel + n - 1) % n,
            Sym::Right | Sym::Tab => (o.sel + 1) % n,
            Sym::Up => o.sel.saturating_sub(cols),
            Sym::Down => (o.sel + cols).min(n - 1),
            Sym::Home => 0,
            Sym::End => n - 1,
            Sym::Enter | Sym::Char(' ') => {
                let i = o.sel;
                return self.choose_window(i);
            }
            _ => return,
        };
        self.hurt_pop();
    }
    fn windows_over(&mut self, x: i32, y: i32) {
        let Some(Pop::Windows(o)) = &mut self.pop else { return };
        if let Some(i) = o.list.iter().position(|s| s.cell.contains(x, y)) {
            if i != o.sel {
                o.sel = i;
                self.hurt_pop();
            }
        }
    }
    fn windows_pressed(&mut self, x: i32, y: i32) {
        let Some(Pop::Windows(o)) = &self.pop else { return };
        match o.list.iter().position(|s| s.cell.contains(x, y)) {
            Some(i) => self.choose_window(i),
            None => self.end_windows(),
        }
    }
    fn draw_windows(&self, c: &mut Canvas, o: &Overview, l: &Look) {
        for (i, s) in o.list.iter().enumerate() {
            let on = i == o.sel;
            if on {
                c.chip(s.cell.inset(4), l.accent);
            }
            c.fill(s.at.inset(-1), l.line);
            c.blit(&s.pic.px, s.pic.w, s.pic.h, s.at.x, s.at.y);
            let Some(w) = self.windows.iter().find(|w| w.id == s.id) else { continue };
            let t = if s.word.is_empty() { w.title.clone() } else { format!("{}  ·  {}", w.title, s.word) };
            let t = fit(&t, s.cell.w - 60);
            let x = s.cell.x + (s.cell.w - text_width(&t) - 22) / 2;
            let y = s.cell.bottom() - 32;
            w.icon(c, x, y, 1);
            c.text(x + 22, y, &t, if on { l.on_accent } else { l.text });
        }
    }

    // --- dictation ---------------------------------------------------------------------------
    fn dictate(&mut self) {
        let helper = format!("{}/py/dictate.py", LIB);
        match self.speak.take() {
            Some(Speak::Listening(c, f, _)) => self.write_down(c, f),
            Some(s @ (Speak::Writing(..) | Speak::Fetching(_))) => {
                if matches!(s, Speak::Fetching(_)) {
                    self.tell("Dictation", "What it needs is still being fetched.");
                }
                self.speak = Some(s);
            }
            None => {
                if self.focus.is_none() {
                    return self.note("Dictation", "First click where the words should go, for example into a letter.", 6);
                }
                let ask_helper = |arg: &str| Command::new("python3").args([&helper, arg]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
                if !ask_helper("have") {
                    if ask_helper("ready") {
                        return self.ask("Dictation", "You speak and this computer writes. Nobody else hears it: it works without the Internet. For that it needs to know what languages sound like: 190 MB from huggingface.co (Whisper, small), once. Fetch it now?", "Fetch it", Do::FetchVoice);
                    }
                    return self.note("Dictation", "Dictation is not set up in this version yet. It is coming in a later update.", 8);
                }
                let f = self.sock_path.with_file_name(format!("kb-dictation-{}.wav", std::process::id()));
                match Command::new("arecord").args(["-q", "-f", "S16_LE", "-c", "1", "-r", "16000", "-t", "wav"]).arg(&f).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                    Ok(c) => {
                        tones::play("point");
                        self.speak = Some(Speak::Listening(c, f, Instant::now()));
                        self.hurt(self.notes_rect());
                        self.notes.retain(|n| n.title != "Dictation");
                        self.note("Dictation", "Listening. Speak now, and press the key again when you are done.", SPEAK_MOST);
                    }
                    Err(_) => self.note("Dictation", "The program that records (arecord) is not here.", 8),
                }
            }
        }
    }
    fn write_down(&mut self, mut c: std::process::Child, f: PathBuf) {
        // (asked to end, it finishes its file)
        sys::end(c.id() as i32);
        let lang = self.settings.get("speak_lang", "auto");
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = c.wait();
            let o = Command::new("python3").arg(format!("{}/py/dictate.py", LIB)).arg("write").arg(&f).arg(lang).stdin(Stdio::null()).output();
            let _ = std::fs::remove_file(&f);
            let _ = tx.send(match o {
                Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
                Ok(o) => Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("It did not work.").to_string()),
                Err(e) => Err(e.to_string()),
            });
        });
        self.speak = Some(Speak::Writing(rx, self.focus));
        self.hurt(self.notes_rect());
        self.notes.retain(|n| n.title != "Dictation");
        self.note("Dictation", "Writing it down…", 60);
    }
    fn fetch_voice(&mut self) {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let c = Command::new("python3").arg(format!("{}/py/dictate.py", LIB)).arg("get").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
            let Ok(mut c) = c else { return drop(tx.send(Err("It did not start.".into()))) };
            use std::io::BufRead;
            for l in c.stdout.take().into_iter().flat_map(|o| std::io::BufReader::new(o).lines()).map_while(Result::ok) {
                if let Ok(n) = l.trim().parse::<i32>() {
                    // (100 is said when it was checked, below)
                    let _ = tx.send(Ok(n.min(99)));
                }
            }
            let _ = tx.send(match c.wait_with_output() {
                Ok(o) if o.status.success() => Ok(100),
                Ok(o) => Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("It did not work.").to_string()),
                Err(e) => Err(e.to_string()),
            });
        });
        self.speak = Some(Speak::Fetching(rx));
        self.note("Dictation", "Fetching what it needs. You can go on working.", 8);
    }
    fn speak_tick(&mut self) {
        match self.speak.take() {
            Some(Speak::Listening(c, f, t)) if t.elapsed() > Duration::from_secs(SPEAK_MOST) => self.write_down(c, f),
            Some(Speak::Writing(rx, id)) => match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => self.speak = Some(Speak::Writing(rx, id)),
                r => {
                    self.hurt(self.notes_rect());
                    self.notes.retain(|n| n.title != "Dictation");
                    match r {
                        Ok(Ok(t)) if !t.is_empty() => self.say_into(id, t),
                        Ok(Ok(_)) => self.note("Dictation", "Nothing was heard. Is the right microphone chosen, and is it loud enough? (Sound, Mic)", 8),
                        Ok(Err(e)) => self.note("Dictation", &e, 10),
                        Err(_) => {}
                    }
                }
            },
            Some(Speak::Fetching(rx)) => {
                let mut last = None;
                while let Ok(r) = rx.try_recv() {
                    last = Some(r);
                }
                match last {
                    Some(Ok(100)) => self.note("Dictation", "It is ready. Click where the words should go, press the key with the microphone, and speak.", 12),
                    Some(Err(e)) => self.note("Dictation", &e, 12),
                    Some(Ok(n)) => {
                        if n % 10 == 0 {
                            self.tell("Dictation", &format!("{}% is here.", n));
                        }
                        self.speak = Some(Speak::Fetching(rx));
                    }
                    None => self.speak = Some(Speak::Fetching(rx)),
                }
            }
            s => self.speak = s,
        }
    }
    /// The words go where somebody would have typed them.
    fn say_into(&mut self, id: Option<u32>, t: String) {
        let Some(id) = id.filter(|id| self.index(*id).is_some()) else {
            self.set_clip(t);
            return self.note("Dictation", "The window is gone. The words were copied: Ctrl+V puts them in elsewhere.", 10);
        };
        let guest = self.win(id).and_then(|w| w.native()).is_some_and(|n| n.guest().is_some());
        self.set_clip(t + " ");
        if self.focus != Some(id) {
            self.set_focus(Some(id));
        }
        if guest { self.wants.push(Want::Paste) } else { self.act(Do::Paste(id)) }
    }
}
