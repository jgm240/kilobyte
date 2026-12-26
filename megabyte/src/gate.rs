//! X programs that are typed into the Terminal while the desktop runs without an
//! X server. They look for one at DISPLAY: the desktop listens there itself.
//! Whoever comes gets a screen in memory (xapp.rs) as those from the menus do,
//! and what both say is passed on, also open files that go along with it.
use crate::sys;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;

pub struct Gate {
    listener: UnixListener,
    path: PathBuf,
    pub display: u32,
}

impl Gate {
    pub fn open() -> io::Result<Gate> {
        let dir = PathBuf::from("/tmp/.X11-unix");
        if !dir.is_dir() {
            std::fs::create_dir(&dir)?;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o1777))?;
        }
        for display in 70..100 {
            let path = dir.join(format!("X{}", display));
            if PathBuf::from(format!("/tmp/.X{}-lock", display)).exists() {
                continue;
            }
            // (one of ours that ended in a hurry left it behind)
            if path.exists() && (UnixStream::connect(&path).is_ok() || std::fs::remove_file(&path).is_err()) {
                continue;
            }
            if let Ok(listener) = UnixListener::bind(&path) {
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
                listener.set_nonblocking(true)?;
                return Ok(Gate { listener, path, display });
            }
        }
        Err(io::Error::other("no free number for an X server"))
    }
    pub fn fd(&self) -> RawFd {
        self.listener.as_raw_fd()
    }
    /// Who came: the connection, and the program's process. Only this user (and
    /// root, for "sudo program").
    pub fn callers(&self) -> Vec<(UnixStream, i32)> {
        let mut v = vec![];
        while let Ok((s, _)) = self.listener.accept() {
            if let Some((pid, uid)) = sys::peer(s.as_raw_fd()) {
                if (uid == sys::uid() || uid == 0) && s.set_nonblocking(false).is_ok() {
                    v.push((s, pid));
                }
            }
        }
        v
    }
}
impl Drop for Gate {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// What a program is called: the name of its file.
pub fn name_of(pid: i32) -> String {
    let t = std::fs::read(format!("/proc/{}/cmdline", pid)).unwrap_or_default();
    let words: Vec<String> = t.split(|b| *b == 0).map(|w| String::from_utf8_lossy(w).into_owned()).filter(|w| !w.is_empty()).collect();
    let base = |s: &str| s.rsplit('/').next().unwrap_or("").to_string();
    let first = base(words.first().map_or("", |s| s));
    // (python3 /usr/bin/program: the program)
    let script = ["python", "perl", "bash", "sh", "ruby", "node"].iter().any(|i| first.starts_with(i));
    match words.get(1) {
        Some(w) if script && !w.starts_with('-') => base(w),
        _ if first.is_empty() => "Program".into(),
        _ => first,
    }
}

/// The first thing a program says, with the cookie of the server it goes to.
fn hello(s: &mut impl Read, cookie: &[u8; 16]) -> io::Result<Vec<u8>> {
    let mut h = [0u8; 12];
    s.read_exact(&mut h)?;
    let big = h[0] == b'B';
    let get = |i: usize| if big { u16::from_be_bytes([h[i], h[i + 1]]) } else { u16::from_le_bytes([h[i], h[i + 1]]) } as usize;
    // (what it has itself is for another server)
    let mut old = vec![0u8; get(6).div_ceil(4) * 4 + get(8).div_ceil(4) * 4];
    s.read_exact(&mut old)?;
    let name = b"MIT-MAGIC-COOKIE-1";
    let put = |n: usize| if big { (n as u16).to_be_bytes() } else { (n as u16).to_le_bytes() };
    let mut out = h[..6].to_vec();
    out.extend(put(name.len()));
    out.extend(put(cookie.len()));
    out.extend([0, 0]);
    out.extend(name);
    out.extend([0, 0]);
    out.extend(cookie);
    Ok(out)
}

/// Pass everything on between a program and the X server `display`, until one of
/// them ends. `open` counts those that are there.
pub fn relay(mut caller: UnixStream, display: u32, cookie: [u8; 16], open: Arc<AtomicI32>) {
    std::thread::spawn(move || {
        let go = || -> io::Result<()> {
            let first = hello(&mut caller, &cookie)?;
            let mut server = UnixStream::connect(format!("/tmp/.X11-unix/X{}", display))?;
            server.write_all(&first)?;
            let (a, b) = (server.try_clone()?, caller.try_clone()?);
            let back = std::thread::spawn(move || {
                let _ = sys::pass_on(a.as_raw_fd(), b.as_raw_fd());
                let _ = b.shutdown(std::net::Shutdown::Both);
            });
            let _ = sys::pass_on(caller.as_raw_fd(), server.as_raw_fd());
            let _ = server.shutdown(std::net::Shutdown::Both);
            let _ = back.join();
            Ok(())
        };
        let mut go = go;
        let _ = go();
        open.fetch_sub(1, Ordering::SeqCst);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cookie_is_put_in() {
        for (big, end) in [(b'l', 0), (b'B', 1)] {
            // (with one of its own, which goes)
            let n = |v: u16| if end == 1 { v.to_be_bytes() } else { v.to_le_bytes() };
            let mut said = vec![big, 0];
            for v in [11, 0, 18, 16, 0] {
                said.extend(n(v));
            }
            said.extend(b"MIT-MAGIC-COOKIE-1\0\0");
            said.extend([7u8; 16]);
            said.extend(b"next");
            let mut r = &said[..];
            let out = hello(&mut r, &[9; 16]).unwrap();
            assert_eq!((out.len(), &out[..6], &out[32..], r), (48, &said[..6], &[9u8; 16][..], &b"next"[..]));
            assert_eq!(out[6..10], [n(18), n(16)].concat());
            // and without
            let mut bare = vec![big, 0];
            for v in [11, 0, 0, 0, 0] {
                bare.extend(n(v));
            }
            assert_eq!(hello(&mut &bare[..], &[9; 16]).unwrap(), out);
        }
        assert!(hello(&mut &b"l\0"[..], &[0; 16]).is_err());
    }

    #[test]
    fn open_files_go_along() {
        let (a, b) = UnixStream::pair().unwrap();
        let (c, d) = UnixStream::pair().unwrap();
        std::thread::spawn(move || sys::pass_on(b.as_raw_fd(), c.as_raw_fd()));
        let path = std::env::temp_dir().join(format!("mb-gate-{}", std::process::id()));
        std::fs::write(&path, "inside").unwrap();
        let f = std::fs::File::open(&path).unwrap();
        sys::send_with(a.as_raw_fd(), b"hello", &[f.as_raw_fd()]).unwrap();
        let mut buf = [0u8; 64];
        let (n, files) = sys::receive_with(d.as_raw_fd(), &mut buf).unwrap();
        assert_eq!((&buf[..n], files.len()), (&b"hello"[..], 1));
        let mut t = String::new();
        std::fs::File::from(files.into_iter().next().unwrap()).read_to_string(&mut t).unwrap();
        assert_eq!(t, "inside");
        drop(a);
        assert_eq!(sys::receive_with(d.as_raw_fd(), &mut buf).unwrap().0, 0);
        std::fs::remove_file(path).unwrap();
    }
}
