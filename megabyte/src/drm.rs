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
    crtc: u32,
    connector: u32,
    fb: u32,
    mode: Mode,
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
        match start(fd.as_raw_fd()) {
            Ok((card, map)) => return Ok((card, fd, map)),
            Err(e) => why = e,
        }
    }
    Err(why)
}

fn start(fd: RawFd) -> io::Result<(Card, Map)> {
    let mut n = Resources::default();
    ioctl_ref(fd, nr::<Resources>(0xa0), &mut n)?;
    let (mut crtcs, mut cons) = (vec![0u32; n.counts[1] as usize], vec![0u32; n.counts[2] as usize]);
    let mut r = Resources { crtcs: crtcs.as_mut_ptr() as u64, connectors: cons.as_mut_ptr() as u64, counts: [0, n.counts[1], n.counts[2], 0], ..Default::default() };
    ioctl_ref(fd, nr::<Resources>(0xa0), &mut r)?;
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
        let Some(mode) = modes.iter().find(|m| m.kind & 8 != 0).or(modes.first()).copied() else { continue };
        // What drives this connector now, or else the first that can.
        let mut crtc = 0;
        for e in std::iter::once(c.encoder).chain(encs).filter(|e| *e != 0) {
            let mut e = Encoder { id: e, ..Default::default() };
            if ioctl_ref(fd, nr::<Encoder>(0xa6), &mut e).is_ok() {
                crtc = if e.crtc != 0 { e.crtc } else { crtcs.iter().enumerate().find(|(i, _)| e.possible_crtcs >> i & 1 == 1).map_or(0, |c| *c.1) };
            }
            if crtc != 0 {
                break;
            }
        }
        if crtc == 0 {
            continue;
        }
        let (w, h) = (mode.h[0] as u32, mode.v[0] as u32);
        let mut d = Dumb { w, h, bpp: 32, ..Default::default() };
        ioctl_ref(fd, nr::<Dumb>(0xb2), &mut d)?;
        // fb, w, h, pitch, bits a pixel, depth, handle
        let mut fb = [0, w, h, d.pitch, 32, 24, d.handle];
        ioctl_ref(fd, nr::<[u32; 7]>(0xae), &mut fb)?;
        let mut at = [d.handle as u64, 0];
        ioctl_ref(fd, nr::<[u64; 2]>(0xb3), &mut at)?;
        let map = Map::at(fd, d.size as usize, true, at[1])?;
        let card = Card { w: w as i32, h: h as i32, stride: d.pitch as usize, changed: Rect::default(), crtc, connector: id, fb: fb[0], mode };
        card.show(fd)?;
        return Ok((card, map));
    }
    Err(io::Error::other("no monitor"))
}

impl Card {
    fn show(&self, fd: RawFd) -> io::Result<i32> {
        let con = [self.connector];
        let mut c = Crtc { connectors: con.as_ptr() as u64, count: 1, id: self.crtc, fb: self.fb, mode_valid: 1, mode: self.mode, ..Default::default() };
        ioctl_ref(fd, nr::<Crtc>(0xa2), &mut c)
    }

    /// The screen on, or off (its controller without a picture).
    pub fn power(&self, fd: RawFd, on: bool) {
        if on {
            let _ = self.show(fd);
        } else {
            let mut c = Crtc { id: self.crtc, ..Default::default() };
            let _ = ioctl_ref(fd, nr::<Crtc>(0xa2), &mut c);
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
}
