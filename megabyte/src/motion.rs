// (Part of desk.rs.) Motion: a window grows out of its sign in the dock when
// it opens or comes back, and goes back into it when it closes or is made
// small. Outlines that zoom, in the manner of desktops of pixels, drawn over
// the picture after it is made, like the pointer, and taken away again.
// Settings > Desktop and windows can turn it off ("motion").

/// How long one takes, in milliseconds.
const ZOOM_MS: u32 = 200;
/// The outlines that follow the first one: how far behind (of the whole way),
/// and whether every pixel is drawn (or every other one).
const TRAIL: [(f32, bool); 3] = [(0.0, true), (0.16, true), (0.32, false)];

pub struct Zoom {
    from: Rect,
    to: Rect,
    start: Instant,
}

impl Desk {
    /// Outlines from one place to another, if Settings want motion.
    fn zoom(&mut self, from: Rect, to: Rect) {
        if from.empty() || to.empty() || from == to || self.lock.is_some() || self.saver.is_some() || !self.set_on("motion") {
            return;
        }
        self.zooms.push(Zoom { from, to, start: Instant::now() });
        // (many at once only make a muddle)
        if self.zooms.len() > 4 {
            self.zooms.remove(0);
        }
    }

    /// Where a program's sign is in the dock, or a little place at the pointer.
    fn dock_spot(&self, app: &str) -> Rect {
        self.rail()
            .into_iter()
            .find(|(_, h)| matches!(h, Hit::App(a) if a == app))
            .map(|(r, _)| Rect::new(r.x + r.w / 2 - 10, r.y + r.h / 2 - 10, 20, 20))
            .unwrap_or(Rect::new(self.pointer.0 - 10, self.pointer.1 - 10, 20, 20))
    }

    /// A window comes out of the dock (true), or goes into it.
    fn zoom_dock(&mut self, id: u32, out: bool) {
        let Some((app, r, seen)) = self.win_ref(id).map(|w| (w.app.clone(), w.rect, w.space == self.space)) else { return };
        if !seen {
            return;
        }
        let d = self.dock_spot(&app);
        if out { self.zoom(d, r) } else { self.zoom(r, d) }
    }

    /// Whether outlines are on their way (and frames have to come quickly).
    fn zooming(&self) -> bool {
        !self.zooms.is_empty() || !self.zoom_last.is_empty() || self.ghost.is_some()
    }

    /// The outlines of this moment over the picture. Gives back the pixels
    /// they cover, to be put back after it is shown, and the places that have
    /// to be shown: where they are now, and where they were.
    fn draw_zooms(&mut self, c: &mut Canvas, now: Instant) -> (Vec<(usize, Color)>, Vec<Rect>) {
        let mut saved = vec![];
        let mut drawn = vec![];
        let ink = self.look.accent;
        for z in &self.zooms {
            let t = now.saturating_duration_since(z.start).as_millis() as f32 / ZOOM_MS as f32;
            for (k, (lag, solid)) in TRAIL.iter().enumerate() {
                let p = t - lag;
                if !(0.0..=1.0).contains(&p) {
                    continue;
                }
                // (quick at first, gently at the end)
                let e = 1.0 - (1.0 - p).powi(3);
                let at = |a: i32, b: i32| a + ((b - a) as f32 * e).round() as i32;
                let r = Rect::new(at(z.from.x, z.to.x), at(z.from.y, z.to.y), at(z.from.w, z.to.w), at(z.from.h, z.to.h));
                let thick = if k == 0 { 2 } else { 1 };
                outline(c, r, thick, *solid, ink, &mut saved);
                drawn.extend([
                    Rect::new(r.x, r.y, r.w, thick),
                    Rect::new(r.x, r.bottom() - thick, r.w, thick),
                    Rect::new(r.x, r.y, thick, r.h),
                    Rect::new(r.right() - thick, r.y, thick, r.h),
                ]);
            }
        }
        // a window's outline while it is moved (Show window contents while moving, off)
        if let Some((_, r)) = self.ghost {
            outline(c, r, 2, false, self.look.text, &mut saved);
            drawn.extend([Rect::new(r.x, r.y, r.w, 2), Rect::new(r.x, r.bottom() - 2, r.w, 2), Rect::new(r.x, r.y, 2, r.h), Rect::new(r.right() - 2, r.y, 2, r.h)]);
        }
        let last = TRAIL[TRAIL.len() - 1].0;
        self.zooms.retain(|z| (now.saturating_duration_since(z.start).as_millis() as f32) < ZOOM_MS as f32 * (1.0 + last));
        let all = c.all();
        let drawn: Vec<Rect> = drawn.into_iter().map(|r| r.and(all)).filter(|r| !r.empty()).collect();
        let mut places = std::mem::replace(&mut self.zoom_last, drawn.clone());
        places.extend(drawn);
        (saved, places)
    }
}

/// A frame `thick` pixels wide (every other pixel, if not solid); what was
/// there goes into `saved`.
fn outline(c: &mut Canvas, r: Rect, thick: i32, solid: bool, ink: Color, saved: &mut Vec<(usize, Color)>) {
    let all = c.all();
    let mut put = |x: i32, y: i32| {
        if all.contains(x, y) && (solid || (x + y) % 2 == 0) {
            let i = (y * c.w + x) as usize;
            saved.push((i, c.px[i]));
            c.px[i] = ink;
        }
    };
    for k in 0..thick {
        for x in r.x..r.right() {
            put(x, r.y + k);
            put(x, r.bottom() - 1 - k);
        }
        for y in r.y + thick..r.bottom() - thick {
            put(r.x + k, y);
            put(r.right() - 1 - k, y);
        }
    }
}
