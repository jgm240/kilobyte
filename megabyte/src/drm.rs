//! The screen by way of the graphics driver (/dev/dri/card*, KMS), for kernels
//! without a framebuffer device: one plain buffer in memory, shown at the
//! size the monitor likes best.
use crate::gfx::Rect;
use crate::sys::{self, ioctl_int, ioctl_ref, Map};
use std::io;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};

const SET_MASTER: u64 = 0x641e;
const DROP_MASTER: u64 = 0x641f;

/// _IOWR('d', nr, T)
fn nr<T>(n: u64) -> u64 {
    3 << 30 | (std::mem::size_of::<T>() as u64) << 16 | 0x6400 | n
}

#[repr(C)]
#[derive(Default)]
struct Resources {
    fbs: u64,
    crtcs: u64,
    connectors: u64,
    encoders: u64,
    /// fbs, crtcs, connectors, encoders
    counts: [u32; 4],
    limits: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Mode {
    clock: u32,
    /// Width, three of its timings, skew, height, ...
    h: [u16; 5],
    v: [u16; 5],
    refresh: u32,
    flags: u32,
    /// 8: the monitor's favourite
    kind: u32,
    name: [[u8; 16]; 2],
}

#[repr(C)]
#[derive(Default)]
struct Connector {
    encoders: u64,
    modes: u64,
    props: u64,
    values: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder: u32,
    id: u32,
    kind: u32,
    kind_id: u32,
    /// 1: something is plugged in
    connection: u32,
    mm: [u32; 2],
    subpixel: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct Encoder {
    id: u32,
    kind: u32,
    crtc: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
#[derive(Default)]
struct Crtc {
    connectors: u64,
    count: u32,
    id: u32,
    fb: u32,
    x: u32,
    y: u32,
    gamma: u32,
    mode_valid: u32,
    mode: Mode,
}

#[repr(C)]
#[derive(Default)]
struct Dumb {
    h: u32,
    w: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

pub struct Card {
    pub w: i32,
    pub h: i32,
    pub stride: usize,
    pub changed: Rect,
    fb: u32,
    /// The monitors that show it: which part each one shows.
    outputs: Vec<Output>,
    /// Controllers of monitors that are plugged in but not used (off).
    unused: Vec<u32>,
    /// The monitors that were plugged in at the start (see plugged).
    seen: Vec<String>,
}

struct Output {
    crtc: u32,
    connector: u32,
    mode: Mode,
    at: Rect,
}

/// Two screens or more (Settings > Screens).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// Only the first one (the computer's own, if it has one).
    One,
    /// All show the same.
    Mirror,
    /// Side by side, the others right (true) or left of the first.
    Extend(bool),
}
impl How {
    pub fn wanted() -> How {
        let s = crate::look::Settings::load();
        match s.get("screens", "extend").as_str() {
            "one" => How::One,
            "mirror" => How::Mirror,
            _ => How::Extend(s.get("screens_side", "right") != "left"),
        }
    }
}

/// Where each monitor's picture goes in one large one: monitor, its mode,
/// where; and how large all of it is. `modes` has each monitor's modes (width,
/// height), its favourite first.
pub fn arrange(modes: &[Vec<(i32, i32)>], how: How) -> (i32, i32, Vec<(usize, usize, Rect)>) {
    let n = modes.iter().take_while(|m| !m.is_empty()).count();
    if n == 0 {
        return (0, 0, vec![]);
    }
    let mut v = vec![];
    match how {
        How::One => v.push((0, 0, (0, 0))),
        How::Mirror => {
            // the largest size all of them have; else each one's largest that
            // is not larger than the first's (shown from the top left)
            let mut first: Vec<(usize, (i32, i32))> = modes[0].iter().copied().enumerate().collect();
            first.sort_by_key(|(i, (w, h))| (-(w * h), *i));
            match first.iter().find(|(_, m)| modes[1..n].iter().all(|o| o.contains(m))) {
                Some(&(_, m)) => (0..n).for_each(|k| v.push((k, modes[k].iter().position(|x| *x == m).unwrap_or(0), (0, 0)))),
                None => {
                    let (fw, fh) = modes[0][0];
                    v.push((0, 0, (0, 0)));
                    for k in 1..n {
                        let fits = modes[k].iter().enumerate().filter(|(_, (w, h))| *w <= fw && *h <= fh).max_by_key(|(i, (w, h))| (w * h, -(*i as i32)));
                        let i = fits.map_or_else(|| modes[k].iter().enumerate().min_by_key(|(_, (w, h))| w * h).map_or(0, |x| x.0), |x| x.0);
                        v.push((k, i, (0, 0)));
                    }
                }
            }
        }
        How::Extend(right) => {
            // in a row, tops level; the first is at the left or at the right end
            let order: Vec<usize> = if right { (0..n).collect() } else { (1..n).rev().chain([0]).collect() };
            let mut x = 0;
            for k in order {
                v.push((k, 0, (x, 0)));
                x += modes[k][0].0;
            }
            v.sort_by_key(|o| o.0);
        }
    }
    let rects: Vec<(usize, usize, Rect)> = v.into_iter().map(|(k, i, (x, y))| (k, i, Rect::new(x, y, modes[k][i].0, modes[k][i].1))).collect();
    let w = rects.iter().map(|r| r.2.right()).max().unwrap_or(0);
    let h = rects.iter().map(|r| r.2.bottom()).max().unwrap_or(0);
    (w, h, rects)
}

pub fn open() -> io::Result<(Card, OwnedFd, Map)> {
    let mut why = io::Error::from(io::ErrorKind::NotFound);
    for i in 0..4 {
        let fd = match sys::open_rw(&format!("/dev/dri/card{}", i)) {
            Ok(fd) => fd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => {
                why = e;
                continue;
            }
        };
        match start(fd.as_raw_fd(), How::wanted()) {
            Ok((card, map)) => return Ok((card, fd, map)),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// A monitor that is plugged in.
struct Monitor {
    id: u32,
    modes: Vec<Mode>,
    /// The controllers that can drive it: the one that does now first.
    crtcs: Vec<u32>,
}

fn controllers(fd: RawFd) -> io::Result<(Vec<u32>, Vec<u32>)> {
    let mut n = Resources::default();
    ioctl_ref(fd, nr::<Resources>(0xa0), &mut n)?;
    let (mut crtcs, mut cons) = (vec![0u32; n.counts[1] as usize], vec![0u32; n.counts[2] as usize]);
    let mut r = Resources { crtcs: crtcs.as_mut_ptr() as u64, connectors: cons.as_mut_ptr() as u64, counts: [0, n.counts[1], n.counts[2], 0], ..Default::default() };
    ioctl_ref(fd, nr::<Resources>(0xa0), &mut r)?;
    crtcs.truncate(r.counts[1] as usize);
    cons.truncate(r.counts[2] as usize);
    Ok((crtcs, cons))
}

/// The connectors that have a monitor ("card0-HDMI-A-1"), as the kernel
/// last saw them: from /sys, without opening the card or asking the monitors.
pub fn plugged() -> Vec<String> {
    plugged_in(std::path::Path::new("/sys/class/drm"))
}
fn plugged_in(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<String>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|n: &String| n.starts_with("card") && n.contains('-'))
        .filter(|n| std::fs::read_to_string(dir.join(n).join("status")).is_ok_and(|s| s.trim() == "connected"))
        .collect();
    v.sort();
    v
}
/// How many monitors the graphics card with the most of them has.
pub fn monitors_plugged() -> usize {
    count(&plugged())
}
fn count(v: &[String]) -> usize {
    let mut cards: Vec<&str> = v.iter().filter_map(|n| n.split('-').next()).collect();
    cards.sort();
    cards.dedup();
    cards.iter().map(|c| v.iter().filter(|n| n.split('-').next() == Some(c)).count()).max().unwrap_or(0)
}

fn monitors(fd: RawFd, crtcs: &[u32]) -> io::Result<Vec<Monitor>> {
    let (_, cons) = controllers(fd)?;
    let mut v = vec![];
    for id in cons {
        // Asked twice: how much there is, then all of it.
        let mut c = Connector { id, ..Default::default() };
        ioctl_ref(fd, nr::<Connector>(0xa7), &mut c)?;
        if c.connection != 1 || c.count_modes == 0 {
            continue;
        }
        let (mut modes, mut encs) = (vec![Mode::default(); c.count_modes as usize], vec![0u32; c.count_encoders as usize]);
        let mut c = Connector { id, modes: modes.as_mut_ptr() as u64, encoders: encs.as_mut_ptr() as u64, count_modes: c.count_modes, count_encoders: c.count_encoders, ..Default::default() };
        ioctl_ref(fd, nr::<Connector>(0xa7), &mut c)?;
        modes.truncate(c.count_modes as usize);
        encs.truncate(c.count_encoders as usize);
        // its favourite first
        if let Some(i) = modes.iter().position(|m| m.kind & 8 != 0) {
            modes[..=i].rotate_right(1);
        }
        // What drives this connector now, then the others that can.
        let mut can = vec![];
        for e in std::iter::once(c.encoder).chain(encs).filter(|e| *e != 0) {
            let mut e = Encoder { id: e, ..Default::default() };
            if ioctl_ref(fd, nr::<Encoder>(0xa6), &mut e).is_ok() {
                if e.crtc != 0 && !can.contains(&e.crtc) {
                    can.insert(0, e.crtc);
                }
                for (i, c) in crtcs.iter().enumerate() {
                    if e.possible_crtcs >> i & 1 == 1 && !can.contains(c) {
                        can.push(*c);
                    }
                }
            }
        }
        if can.is_empty() {
            continue;
        }
        // (the computer's own screen first: eDP, LVDS, DSI)
        let own = matches!(c.kind, 14 | 7 | 16);
        let m = Monitor { id, modes, crtcs: can };
        if own { v.insert(0, m) } else { v.push(m) }
    }
    Ok(v)
}

fn start(fd: RawFd, how: How) -> io::Result<(Card, Map)> {
    let (crtcs, _) = controllers(fd)?;
    let all = monitors(fd, &crtcs)?;
    // each monitor gets a controller of its own
    let mut used: Vec<u32> = vec![];
    let mut mons: Vec<(&Monitor, u32)> = vec![];
    for m in &all {
        if let Some(c) = m.crtcs.iter().find(|c| !used.contains(c)) {
            used.push(*c);
            mons.push((m, *c));
        }
    }
    if mons.is_empty() {
        return Err(io::Error::other("no monitor"));
    }
    let sizes: Vec<Vec<(i32, i32)>> = mons.iter().map(|(m, _)| m.modes.iter().map(|x| (x.h[0] as i32, x.v[0] as i32)).collect()).collect();
    let (w, h, plan) = arrange(&sizes, how);
    let mut d = Dumb { w: w as u32, h: h as u32, bpp: 32, ..Default::default() };
    ioctl_ref(fd, nr::<Dumb>(0xb2), &mut d)?;
    // fb, w, h, pitch, bits a pixel, depth, handle
    let mut fb = [0, w as u32, h as u32, d.pitch, 32, 24, d.handle];
    ioctl_ref(fd, nr::<[u32; 7]>(0xae), &mut fb)?;
    let mut at = [d.handle as u64, 0];
    ioctl_ref(fd, nr::<[u64; 2]>(0xb3), &mut at)?;
    let map = Map::at(fd, d.size as usize, true, at[1])?;
    let outputs: Vec<Output> = plan.iter().map(|(k, i, r)| Output { crtc: mons[*k].1, connector: mons[*k].0.id, mode: mons[*k].0.modes[*i], at: *r }).collect();
    let unused = mons.iter().map(|m| m.1).filter(|c| !outputs.iter().any(|o| o.crtc == *c)).collect();
    let card = Card { w, h, stride: d.pitch as usize, changed: Rect::default(), fb: fb[0], outputs, unused, seen: plugged() };
    card.show(fd)?;
    Ok((card, map))
}

impl Card {
    fn show(&self, fd: RawFd) -> io::Result<i32> {
        for c in &self.unused {
            let mut c = Crtc { id: *c, ..Default::default() };
            let _ = ioctl_ref(fd, nr::<Crtc>(0xa2), &mut c);
        }
        let mut done = Ok(0);
        for (i, o) in self.outputs.iter().enumerate() {
            let con = [o.connector];
            let mut c = Crtc { connectors: con.as_ptr() as u64, count: 1, id: o.crtc, fb: self.fb, x: o.at.x as u32, y: o.at.y as u32, mode_valid: 1, mode: o.mode, ..Default::default() };
            let r = ioctl_ref(fd, nr::<Crtc>(0xa2), &mut c);
            // (the first one has to work; another one may refuse)
            if i == 0 {
                done = r;
            }
        }
        done
    }

    /// Where each monitor's part is, the computer's own first.
    pub fn screens(&self) -> Vec<Rect> {
        let mut v: Vec<Rect> = vec![];
        for o in &self.outputs {
            if !v.contains(&o.at) {
                v.push(o.at);
            }
        }
        v
    }

    /// Whether monitors were plugged in or out since the start.
    pub fn plugs_changed(&self) -> bool {
        plugged() != self.seen
    }

    /// The screen on, or off (its controllers without a picture).
    pub fn power(&self, fd: RawFd, on: bool) {
        if on {
            let _ = self.show(fd);
        } else {
            for o in &self.outputs {
                let mut c = Crtc { id: o.crtc, ..Default::default() };
                let _ = ioctl_ref(fd, nr::<Crtc>(0xa2), &mut c);
            }
        }
    }

    pub fn master(&self, fd: RawFd, on: bool) {
        let _ = ioctl_int(fd, if on { SET_MASTER } else { DROP_MASTER }, 0);
        if on {
            let _ = self.show(fd);
        }
    }

    pub fn flush(&mut self, fd: RawFd) {
        let r = std::mem::take(&mut self.changed).and(Rect::new(0, 0, self.w, self.h));
        if !r.empty() {
            let clip = [r.x as u16, r.y as u16, r.right() as u16, r.bottom() as u16];
            // framebuffer, flags, colour, one rectangle, and where that is
            let at = clip.as_ptr() as u64;
            let mut d = [self.fb, 0, 0, 1, at as u32, (at >> 32) as u32];
            // (drivers that show the memory itself do not have this)
            let _ = ioctl_ref(fd, nr::<[u32; 6]>(0xb1), &mut d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_have_the_numbers_of_the_kernel() {
        assert_eq!(nr::<Resources>(0xa0), 0xc04064a0);
        assert_eq!(nr::<Connector>(0xa7), 0xc05064a7);
        assert_eq!(nr::<Encoder>(0xa6), 0xc01464a6);
        assert_eq!(nr::<Crtc>(0xa2), 0xc06864a2);
        assert_eq!(nr::<Dumb>(0xb2), 0xc02064b2);
        assert_eq!(std::mem::size_of::<Mode>(), 68);
    }

    #[test]
    fn two_screens_side_by_side_or_the_same() {
        let laptop = vec![(2560, 1664), (1920, 1200), (1280, 800)];
        let tv = vec![(1920, 1080), (1280, 800), (1024, 768)];
        // side by side: each its favourite, tops level
        let (w, h, v) = arrange(&[laptop.clone(), tv.clone()], How::Extend(true));
        assert_eq!((w, h), (4480, 1664));
        assert_eq!(v, vec![(0, 0, Rect::new(0, 0, 2560, 1664)), (1, 0, Rect::new(2560, 0, 1920, 1080))]);
        // the other one on the left
        let (w, _, v) = arrange(&[laptop.clone(), tv.clone()], How::Extend(false));
        assert_eq!(w, 4480);
        assert_eq!((v[0].2.x, v[1].2.x), (1920, 0));
        // the same on both: the largest size both have
        let (w, h, v) = arrange(&[laptop.clone(), tv.clone()], How::Mirror);
        assert_eq!((w, h), (1280, 800));
        assert_eq!((v[0].1, v[1].1), (2, 1));
        // none in common: the first's, and the other's largest that fits
        let (w, h, v) = arrange(&[vec![(2560, 1664)], vec![(3840, 2160), (1920, 1080)]], How::Mirror);
        assert_eq!((w, h), (2560, 1664));
        assert_eq!(v[1], (1, 1, Rect::new(0, 0, 1920, 1080)));
        // only the first, or only one there
        assert_eq!(arrange(&[laptop.clone(), tv.clone()], How::One).2.len(), 1);
        assert_eq!(arrange(&[tv.clone()], How::Extend(true)), (1920, 1080, vec![(0, 0, Rect::new(0, 0, 1920, 1080))]));
        assert_eq!(arrange(&[], How::Mirror).0, 0);
    }

    #[test]
    fn monitors_are_seen_plugged_in() {
        let d = std::env::temp_dir().join(format!("mb-drm-{}", std::process::id()));
        for (n, st) in [("card0-eDP-1", "connected"), ("card0-HDMI-A-1", "connected"), ("card0-DP-1", "disconnected"), ("card1-HDMI-A-2", "connected"), ("renderD128", "")] {
            std::fs::create_dir_all(d.join(n)).unwrap();
            if !st.is_empty() {
                std::fs::write(d.join(n).join("status"), format!("{}\n", st)).unwrap();
            }
        }
        let v = plugged_in(&d);
        assert_eq!(v, ["card0-HDMI-A-1", "card0-eDP-1", "card1-HDMI-A-2"]);
        // (two cards: the one with the most counts)
        assert_eq!(count(&v), 2);
        assert_eq!(count(&v[2..]), 1);
        assert_eq!(count(&[]), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
