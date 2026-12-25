//! A window of an X program on the desktop. The program draws into it itself
//! (wm.rs puts it there); the desktop has only its frame, and says which parts
//! of it can be seen.
use crate::gfx::{Canvas, Rect};
use crate::keys::Key;
use crate::look::Look;
use crate::natives::{Mouse, Native};
use crate::vector::Img;
use crate::x11::Id;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// What the window manager knows about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub id: Id,
    pub title: String,
    pub class: String,
    pub icon: Vec<u32>,
    /// Its inside, in pixels of the desktop.
    pub size: (i32, i32),
    /// Neither smaller nor larger than that (0: as one likes).
    pub least: (i32, i32),
    pub most: (i32, i32),
    /// It belongs to this one, and that waits until it is answered.
    pub owner: Id,
    pub modal: bool,
    pub pid: u32,
    /// The program of the Programs menu it was started as.
    pub app: String,
    pub full: bool,
    pub large: bool,
    /// It draws its own title bar.
    pub bare: bool,
}

/// What the desktop wants from the window manager.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tell {
    Close(Id),
    /// It did not listen.
    Kill(Id),
}

/// Where a program's window is, and what of it can be seen (in pixels of the
/// desktop, from its own corner).
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: Id,
    pub at: Rect,
    pub seen: Vec<Rect>,
    pub full: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub spots: Vec<Spot>,
    /// Who has the keyboard; None: the desktop.
    pub focus: Option<Id>,
    /// Where windows may be.
    pub work: Rect,
    pub tells: Vec<Tell>,
}

pub struct Guest {
    pub info: Info,
    pub tells: Vec<Tell>,
    closing: Option<Instant>,
    pics: RefCell<HashMap<i32, Option<Rc<Img>>>>,
}
impl Guest {
    pub fn new(info: Info) -> Guest {
        Guest { info, tells: vec![], closing: None, pics: Default::default() }
    }
    pub fn change(&mut self, f: impl FnOnce(&mut Info)) {
        f(&mut self.info);
        self.pics.borrow_mut().clear();
    }
}
impl Native for Guest {
    fn title(&self) -> String {
        if self.info.title.is_empty() { self.info.class.clone() } else { self.info.title.clone() }
    }
    fn size(&self) -> (i32, i32) {
        self.info.size
    }
    /// (what shows until the program has drawn)
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
    }
    fn key(&mut self, _: &Key) -> bool {
        false
    }
    fn mouse(&mut self, _: Mouse, _: i32, _: i32, _: Rect) -> bool {
        false
    }
    fn closing(&mut self) -> bool {
        // (it may ask whether to save something; if it does nothing at all, the second click counts)
        let stuck = self.closing.is_some_and(|t| t.elapsed() > Duration::from_secs(4) && t.elapsed() < Duration::from_secs(60));
        self.closing = Some(Instant::now());
        self.tells.push(if stuck { Tell::Kill(self.info.id) } else { Tell::Close(self.info.id) });
        false
    }
    fn icon(&self, n: i32) -> Option<Rc<Img>> {
        if self.info.app.starts_with("mb:") {
            return None;
        }
        self.pics.borrow_mut().entry(n).or_insert_with(|| crate::appicon::from_window(&self.info.icon, n).map(Rc::new).or_else(|| crate::appicon::of(&format!("icon:{}", self.info.class.to_lowercase()), n))).clone()
    }
    fn process(&self) -> Option<u32> {
        (self.info.pid > 0).then_some(self.info.pid)
    }
    fn guest(&mut self) -> Option<&mut Guest> {
        Some(self)
    }
    fn bare(&self) -> bool {
        self.info.bare
    }
    fn x_id(&self) -> Id {
        self.info.id
    }
    fn dump(&self) -> String {
        format!("X window {:#x} {} {}", self.info.id, self.info.class, self.info.title)
    }
}

/// What is left of `r` without `holes`, as rectangles that do not overlap.
pub fn without(r: Rect, holes: &[Rect]) -> Vec<Rect> {
    let mut left = vec![r];
    for h in holes {
        let mut next = Vec::with_capacity(left.len() + 3);
        for q in left {
            let x = q.and(*h);
            if x.empty() {
                next.push(q);
                continue;
            }
            for p in [
                Rect::new(q.x, q.y, q.w, x.y - q.y),
                Rect::new(q.x, x.bottom(), q.w, q.bottom() - x.bottom()),
                Rect::new(q.x, x.y, x.x - q.x, x.h),
                Rect::new(x.right(), x.y, q.right() - x.right(), x.h),
            ] {
                if !p.empty() {
                    next.push(p);
                }
            }
        }
        left = next;
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_is_all_that_is_not_covered() {
        let r = Rect::new(3, 5, 40, 30);
        let holes = [Rect::new(0, 0, 10, 10), Rect::new(20, 12, 8, 9), Rect::new(24, 15, 90, 4), Rect::new(3, 34, 40, 9), Rect::new(100, 100, 5, 5)];
        let v = without(r, &holes);
        for y in 0..50 {
            for x in 0..60 {
                let want = r.contains(x, y) && !holes.iter().any(|h| h.contains(x, y));
                assert_eq!(v.iter().filter(|q| q.contains(x, y)).count(), want as usize, "{} {}", x, y);
            }
        }
        assert!(without(r, &[r.inset(-1)]).is_empty());
        assert_eq!(without(r, &[]), [r]);
    }
}
