// (Part of desk.rs.) What was copied lately, and pictures of the screen.

/// So much is remembered; only in memory, until the end of the session.
const CLIPS: usize = 30;
const CLIP_ROW: i32 = 36;

/// Something that was copied.
enum Clip {
    Text(String),
    /// A picture of the screen: its file, and a small one of it.
    Shot(PathBuf, Rc<Canvas>),
}

/// What of the screen a picture is wanted of.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shoot {
    All,
    /// The window in use.
    Window,
    /// Somebody chooses: the screen stands still until then.
    Part,
    /// All windows, for the overview.
    Windows,
}

/// The screen as it was, to choose a part of it.
struct Frozen {
    /// With every pixel of the screen, and as the desktop draws.
    real: Canvas,
    small: Canvas,
    /// The windows, from the front.
    places: Vec<Rect>,
    from: Option<(i32, i32)>,
    now: Rect,
}

/// A part of a picture.
fn cut_out(c: &Canvas, r: Rect) -> Canvas {
    let r = r.and(c.all());
    let mut o = Canvas::new(r.w, r.h);
    o.px = (r.y..r.bottom()).flat_map(|y| c.px[(y * c.w + r.x) as usize..(y * c.w + r.right()) as usize].iter().map(|p| p & 0xffffff)).collect();
    o.px.resize((o.w * o.h) as usize, 0);
    o
}
/// The same in another size: the mean of what falls together.
fn sized(c: &Canvas, w: i32, h: i32) -> Canvas {
    let mut o = Canvas::new(w, h);
    for (i, p) in o.px.iter_mut().enumerate() {
        let (x, y) = (i as i32 % w, i as i32 / w);
        let span = |a: i32, of: i32, all: i32| (a * all / of, ((a + 1) * all / of).max(a * all / of + 1).min(all));
        let ((x0, x1), (y0, y1)) = (span(x, w, c.w), span(y, h, c.h));
        let mut s = [0u32; 4];
        for yy in (y0..y1).step_by(((y1 - y0) / 8).max(1) as usize) {
            for xx in (x0..x1).step_by(((x1 - x0) / 8).max(1) as usize) {
                let q = c.px[(yy * c.w + xx) as usize];
                s = [s[0] + (q >> 16 & 255), s[1] + (q >> 8 & 255), s[2] + (q & 255), s[3] + 1];
            }
        }
        let n = s[3].max(1);
        *p = (s[0] / n) << 16 | (s[1] / n) << 8 | s[2] / n;
    }
    o
}

impl Desk {
    // --- what was copied -------------------------------------------------------------------
    fn remember(&mut self, c: Clip) {
        if !self.set_on("clips") {
            return;
        }
        match &c {
            // (a whole book is copied, but not kept)
            Clip::Text(t) if t.trim().is_empty() || t.len() > 200_000 => return,
            Clip::Text(t) => self.clips.retain(|o| !matches!(o, Clip::Text(u) if u == t)),
            Clip::Shot(p, _) => self.clips.retain(|o| !matches!(o, Clip::Shot(q, _) if q == p)),
        }
        self.clips.insert(0, c);
        self.clips.truncate(CLIPS);
    }
    /// A password manager says that this is a password: it can be put in, and is
    /// kept nowhere.
    pub fn set_secret_clip(&mut self, t: String) {
        let _ = std::fs::remove_file(clipboard_file());
        (self.clip, self.clip_png) = (t, None);
    }
    /// The picture that was copied last, if it was one.
    pub fn copied_picture(&self) -> Option<&Rc<Vec<u8>>> {
        self.clip_png.as_ref()
    }
    fn show_clips(&mut self) {
        if self.clips.is_empty() {
            let t = if self.set_on("clips") { "Nothing was copied yet. Mark text with the mouse and press Ctrl+C." } else { "This is switched off: Settings, Desktop and windows." };
            return self.note("Copied", t, 8);
        }
        self.show_pop(Pop::Clips(0));
    }
    /// How many fit, and the first one shown.
    fn clip_rows(&self, sel: usize) -> (usize, usize) {
        let n = self.clips.len().min(((self.size.1 - 140) / CLIP_ROW).clamp(3, 12) as usize);
        (n, (sel + 1).saturating_sub(n))
    }
    fn clips_rect(&self, sel: usize) -> Rect {
        let (w, h) = self.size;
        let (n, _) = self.clip_rows(sel);
        let (bw, bh) = (460.min(w - 20), n as i32 * CLIP_ROW + 78);
        Rect::new((w - bw) / 2, (h - bh) / 2, bw, bh)
    }
    fn forget_box(r: Rect) -> Rect {
        Rect::new(r.right() - 112, r.bottom() - 34, 100, 26)
    }
    fn clip_at(&self, r: Rect, sel: usize, x: i32, y: i32) -> Option<usize> {
        let (n, top) = self.clip_rows(sel);
        let i = (y - r.y - 34).div_euclid(CLIP_ROW);
        ((r.x..r.right()).contains(&x) && (0..n as i32).contains(&i)).then_some(top + i as usize)
    }
    fn draw_clips(&self, c: &mut Canvas, r: Rect, sel: usize, l: &Look) {
        c.text(r.x + 14, r.y + 10, "What you copied", l.accent);
        let (n, top) = self.clip_rows(sel);
        for (k, clip) in self.clips.iter().enumerate().skip(top).take(n) {
            let q = Rect::new(r.x + 8, r.y + 34 + (k - top) as i32 * CLIP_ROW, r.w - 16, CLIP_ROW - 3);
            let on = k == sel;
            c.chip(q, if on { l.accent } else { l.well });
            let ink = if on { l.on_accent } else { l.text };
            if k < 9 {
                c.text(q.x + 9, q.y + 8, &(k + 1).to_string(), if on { ink } else { l.dim });
            }
            let mut x = q.x + 28;
            let words = match clip {
                Clip::Text(t) => {
                    let one = t.split_whitespace().take(60).collect::<Vec<_>>().join(" ");
                    let more = t.trim().lines().count();
                    if more > 1 { format!("{}   ({} lines)", fit(&one, q.w - 150), more) } else { one }
                }
                Clip::Shot(p, small) => {
                    c.fill(Rect::new(x - 1, q.y + 2, small.w + 2, small.h + 2), l.line);
                    c.blit(&small.px, small.w, small.h, x, q.y + 3);
                    x += small.w + 10;
                    p.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned())
                }
            };
            c.text_fit(x, q.y + 8, q.right() - x - 10, &words, ink);
        }
        c.text_fit(r.x + 14, r.bottom() - 28, r.w - 140, "Enter puts it in, Delete forgets it", l.dim);
        button(c, Desk::forget_box(r), "Forget all", l, false);
    }
    fn clips_key(&mut self, k: &Key) {
        let Some(Pop::Clips(sel)) = &self.pop else { return };
        let (sel, n) = (*sel, self.clips.len());
        let to = match k.sym {
            Sym::Down | Sym::Tab => (sel + 1) % n.max(1),
            Sym::Up => (sel + n.max(1) - 1) % n.max(1),
            Sym::Home => 0,
            Sym::End => n.saturating_sub(1),
            Sym::PageDown => (sel + 8).min(n.saturating_sub(1)),
            Sym::PageUp => sel.saturating_sub(8),
            Sym::Enter => return self.choose_clip(sel),
            Sym::Char(c @ '1'..='9') if ((c as usize) - ('1' as usize)) < n => return self.choose_clip(c as usize - '1' as usize),
            Sym::Delete => {
                self.hurt_pop();
                self.clips.remove(sel);
                if self.clips.is_empty() {
                    return self.end_pop();
                }
                sel.min(self.clips.len() - 1)
            }
            _ => sel,
        };
        self.pop = Some(Pop::Clips(to));
        self.hurt_pop();
    }
    fn clips_pressed(&mut self, r: Rect, sel: usize, x: i32, y: i32) {
        if Desk::forget_box(r).contains(x, y) {
            self.end_pop();
            self.clips.clear();
        } else if let Some(i) = self.clip_at(r, sel, x, y) {
            self.choose_clip(i);
        }
    }
    /// It is the one copied last from now on, and it goes where somebody types.
    fn choose_clip(&mut self, i: usize) {
        self.end_pop();
        if i >= self.clips.len() {
            return;
        }
        let id = self.focus;
        let guest = id.and_then(|id| self.win(id)).and_then(|w| w.native()).is_some_and(|n| n.guest().is_some());
        match self.clips.remove(i) {
            Clip::Text(t) => {
                self.set_clip(t.clone());
                // (switched off in the meantime: it was still wanted)
                if guest {
                    return self.wants.push(Want::Paste);
                }
                if let Some(id) = id {
                    self.act(Do::Paste(id));
                }
            }
            Clip::Shot(p, small) => match std::fs::read(&p) {
                Ok(d) => {
                    self.clips.insert(0, Clip::Shot(p, small));
                    self.clip_png = Some(Rc::new(d));
                    if guest {
                        self.wants.push(Want::Paste);
                    } else {
                        self.note("Copied", "Ctrl+V puts the picture into programs that take pictures, such as a letter in LibreOffice.", 8);
                    }
                }
                Err(_) => self.note("Copied", "This picture is not there any more.", 6),
            },
        }
    }

    // --- pictures of the screen -------------------------------------------------------------
    fn shoot(&mut self, what: Shoot) {
        self.shoot_at = None;
        self.notes_rect_gone();
        self.wants.push(Want::Look(what));
    }
    /// (no picture of the message about the last picture)
    fn notes_rect_gone(&mut self) {
        if self.notes.iter().any(|n| n.title == "Screenshot") {
            self.hurt(self.notes_rect());
            self.notes.retain(|n| n.title != "Screenshot");
        }
    }
    /// The screen's own pixels, as they are now.
    pub fn looked(&mut self, what: Shoot, real: Canvas) {
        let (w, h) = self.size;
        let all = self.all();
        match what {
            Shoot::All => self.keep_shot(real),
            Shoot::Window => {
                let r = self.focus.and_then(|id| self.win(id)).map_or(all, |w| w.rect);
                self.keep_part(&real, r);
            }
            Shoot::Windows => self.windows_seen(Some(&real)),
            Shoot::Part => {
                self.end_pop();
                self.drag = None;
                let small = if (real.w, real.h) == (w, h) { cut_out(&real, all) } else { sized(&real, w, h) };
                let places = self.windows.iter().rev().filter(|w| self.visible(w)).map(|w| w.rect.and(all)).collect();
                self.frozen = Some(Frozen { real, small, places, from: None, now: Rect::default() });
                self.hurt_all();
            }
        }
    }
    fn keep_part(&mut self, real: &Canvas, r: Rect) {
        let (w, h) = self.size;
        let r = r.and(self.all());
        // (from the desktop's pixels to the screen's)
        let (x, y) = (r.x * real.w / w, r.y * real.h / h);
        let part = Rect::new(x, y, r.right() * real.w / w - x, r.bottom() * real.h / h - y);
        self.keep_shot(cut_out(real, part));
    }
    fn keep_shot(&mut self, c: Canvas) {
        tones::play("shot");
        let t = sys::now();
        let name = format!("Screenshot-{:04}-{:02}-{:02}-{:02}{:02}{:02}.png", t.year + 1900, t.month + 1, t.day, t.hour, t.min, t.sec);
        let tx = self.jobs.0.clone();
        // (a large one takes a moment)
        std::thread::spawn(move || {
            let dir = home().join("Pictures");
            let _ = std::fs::create_dir_all(&dir);
            let k = (48.0 / c.w as f32).min(28.0 / c.h as f32);
            let small = sized(&c, ((c.w as f32 * k) as i32).max(1), ((c.h as f32 * k) as i32).max(1));
            let d = png::encode(&c.px, c.w, c.h, false);
            let r = natives::free_name(&dir, &name).ok_or_else(|| "there are too many".to_string()).and_then(|p| std::fs::write(&p, &d).map(|_| p).map_err(|e| e.to_string()));
            let _ = tx.send(Job::Shot(r, d, small));
        });
    }
    fn shot_kept(&mut self, r: Result<PathBuf, String>, d: Vec<u8>, small: Canvas) {
        match r {
            Ok(p) => {
                self.clip_png = Some(Rc::new(d));
                self.remember(Clip::Shot(p.clone(), Rc::new(small)));
                self.note_with("Screenshot", "It is in your folder Pictures. Ctrl+V puts it into a letter.", 10, Some(("Look at it".into(), Do::Open(p, false))));
            }
            Err(e) => {
                tones::play("error");
                self.note("Screenshot", &format!("Not saved: {}", e), 8);
            }
        }
    }

    /// The bar over the frozen screen, and its buttons.
    fn frozen_bar(&self) -> (Rect, [(Rect, &'static str); 3]) {
        let names = ["Whole screen", "In 5 seconds", "Cancel"];
        let widths = names.map(|n| text_width(n) + 22);
        let w = (widths.iter().sum::<i32>() + 40).max(320).min(self.size.0 - 8);
        let b = Rect::new((self.size.0 - w) / 2, 10, w, 64);
        let mut x = b.x + (w - widths.iter().sum::<i32>() - 16) / 2;
        let mut i = 0;
        (b, names.map(|n| {
            let r = Rect::new(x, b.y + 32, widths[i], 24);
            x = r.right() + 8;
            i += 1;
            (r, n)
        }))
    }
    /// The part that would be taken now.
    fn frozen_part(&self) -> Rect {
        let Some(f) = &self.frozen else { return Rect::default() };
        let (x, y) = self.pointer;
        if f.from.is_some() {
            f.now
        } else if self.frozen_bar().0.contains(x, y) {
            Rect::default()
        } else {
            f.places.iter().find(|r| r.contains(x, y)).copied().unwrap_or_default()
        }
    }
    fn draw_frozen(&self, c: &mut Canvas, l: &Look) {
        let Some(f) = &self.frozen else { return };
        c.blit(&f.small.px, f.small.w, f.small.h, 0, 0);
        let (all, r) = (self.all(), self.frozen_part());
        if r.empty() {
            c.shade(all, 0, 90);
        } else {
            for q in without(all, &[r]) {
                c.shade(q, 0, 120);
            }
            c.frame(r.inset(-2), 2, l.accent);
            let k = f.real.w as f32 / self.size.0.max(1) as f32;
            let t = format!("{} × {}", (r.w as f32 * k) as i32, (r.h as f32 * k) as i32);
            let n = text_width(&t) + 12;
            let y = if r.y > 24 { r.y - 24 } else { r.y + 4 };
            let q = Rect::new((r.right() - n).clamp(0, (all.w - n).max(0)), y, n, 20);
            c.chip(q, l.accent);
            c.text(q.x + 6, q.y + 2, &t, l.on_accent);
        }
        let (b, buttons) = self.frozen_bar();
        if f.from.is_none() {
            c.shadow(b, corner(b), SHADOW, l.line);
            self.raised(c, b, l);
            c.text_center(Rect::new(b.x, b.y + 8, b.w, 18), "Drag over a part, or click a window", l.text);
            for (r, n) in buttons {
                button(c, r, n, l, n == "Whole screen");
            }
        }
    }
    fn thaw(&mut self) -> Option<Frozen> {
        self.hurt_all();
        self.frozen.take()
    }
    fn frozen_input(&mut self, i: Input) {
        self.hurt_all();
        match i {
            Input::Move(x, y) => {
                self.pointer = (x, y);
                if let Some(f) = &mut self.frozen {
                    if let Some((a, b)) = f.from {
                        f.now = Rect::new(a.min(x), b.min(y), (x - a).abs() + 1, (y - b).abs() + 1);
                    }
                }
            }
            Input::Button(1, true) => {
                let at = self.pointer;
                match self.frozen_bar().1.iter().find(|b| b.0.contains(at.0, at.1)).map(|b| b.1) {
                    Some("Whole screen") => if let Some(f) = self.thaw() { self.keep_shot(f.real) },
                    Some("In 5 seconds") => {
                        self.thaw();
                        self.shoot_at = Some(Instant::now() + Duration::from_secs(5));
                    }
                    Some(_) => {
                        self.thaw();
                    }
                    None if self.frozen_bar().0.contains(at.0, at.1) => {}
                    None => if let Some(f) = &mut self.frozen { (f.from, f.now) = (Some(at), Rect::default()) },
                }
            }
            Input::Button(1, false) if self.frozen.as_ref().is_some_and(|f| f.from.is_some()) => {
                let small = self.frozen.as_ref().is_some_and(|f| f.now.w < 5 || f.now.h < 5);
                if let Some(f) = &mut self.frozen {
                    if small {
                        f.from = None;           // (a click: the window there, or everything)
                    }
                }
                let r = self.frozen_part();
                if let Some(f) = self.thaw() {
                    self.keep_part(&f.real, if r.empty() { self.all() } else { r });
                }
            }
            Input::Button(3, true) => {
                self.thaw();
            }
            Input::Key(k) => match k.sym {
                Sym::Esc => {
                    self.thaw();
                }
                Sym::Enter | Sym::Print => if let Some(f) = self.thaw() { self.keep_shot(f.real) },
                _ => {}
            },
            _ => {}
        }
    }
    /// The delayed one.
    fn shoot_tick(&mut self) {
        if self.shoot_at.is_some_and(|t| Instant::now() >= t) {
            self.shoot(Shoot::All);
        }
    }
}
