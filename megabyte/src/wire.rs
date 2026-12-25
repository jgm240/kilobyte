//! What programs fetch from the Internet without making anybody wait: the
//! answers of Kilobyte's helpers (py/*.py) and pictures.
use crate::gfx::{Canvas, Rect};
use crate::natives::{decode, Picture};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, SystemTime};

pub fn helper(name: &str) -> PathBuf {
    let lib = if cfg!(test) { concat!(env!("CARGO_MANIFEST_DIR"), "/../rootfs/usr/lib/kilobyte") } else { "/usr/lib/kilobyte" };
    Path::new(lib).join("py").join(name)
}

/// A question to a helper: its words, or what it says is wrong.
pub struct Job(Receiver<Result<String, String>>);

pub fn ask(script: &str, args: &[&str]) -> Job {
    let (tx, rx) = channel();
    let mut c = Command::new("python3");
    c.arg(helper(script)).args(args).stdin(Stdio::null());
    std::thread::spawn(move || {
        let _ = tx.send(match c.output() {
            Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().lines().last().unwrap_or("It did not work.").to_string()),
            Err(_) => Err("Python is needed for this.".into()),
        });
    });
    Job(rx)
}

impl Job {
    #[cfg(test)]
    pub fn ready(t: &str) -> Job {
        let (tx, rx) = channel();
        let _ = tx.send(Ok(t.into()));
        Job(rx)
    }
    /// Its answer, once.
    pub fn done(&self) -> Option<Result<String, String>> {
        match self.0.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("It did not work.".into())),
        }
    }
}

/// Look at a job that may be there; it goes when it has answered.
pub fn answer(j: &mut Option<Job>) -> Option<Result<String, String>> {
    let r = j.as_ref()?.done()?;
    *j = None;
    Some(r)
}

// --- pictures ----------------------------------------------------------------------
const AT_ONCE: usize = 4;
const KEEP: usize = 160;
type Key = (String, i32);

/// Pictures of web addresses, fetched when they are first asked for.
pub struct Pics {
    have: HashMap<Key, Option<Rc<Picture>>>,
    wait: Vec<Key>,
    coming: Vec<Key>,
    tx: Sender<(Key, Option<Picture>)>,
    rx: Receiver<(Key, Option<Picture>)>,
}

fn folder() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME").map_or_else(|| crate::look::home().join(".cache"), PathBuf::from).join("kilobyte/pictures")
}

/// Whether these are the first bytes of a picture. (ffmpeg would also open
/// lists that name other files.)
fn is_picture(b: &[u8]) -> bool {
    b.starts_with(b"\xff\xd8\xff") || b.starts_with(b"\x89PNG\r\n") || b.starts_with(b"GIF8") || (b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP")) || (b.get(4..8) == Some(b"ftyp") && matches!(b.get(8..11), Some(b"avi" | b"mif")))
}

fn fetch(url: &str, size: i32) -> Option<Picture> {
    let dir = folder();
    std::fs::create_dir_all(&dir).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let file = dir.join(format!("{:016x}", h.finish()));
    if !file.is_file() {
        let new = dir.join(format!("{:016x}.{}.{}", h.finish(), std::process::id(), size));
        let get = || Command::new("curl")
            .args(["-sSLgf", "--max-time", "40", "--connect-timeout", "15", "--proto", "=http,https", "--proto-redir", "=http,https", "--max-filesize", "15000000"])
            .args(["-A", "Mozilla/5.0 (X11; Linux) Megabyte/1.0", "-o"])
            .arg(&new)
            .args(["--", url])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_or(-1, |s| s.code().unwrap_or(-1));
        // (6: the name was not found; many routers do not answer every question)
        let mut code = get();
        for ms in [400, 1000, 2000] {
            if code == 6 {
                std::thread::sleep(Duration::from_millis(ms));
                code = get();
            }
        }
        let ok = code == 0;
        let mut first = [0u8; 16];
        let fine = ok && std::fs::File::open(&new).is_ok_and(|mut f| std::io::Read::read_exact(&mut f, &mut first).is_ok()) && is_picture(&first);
        if !fine || std::fs::rename(&new, &file).is_err() {
            let _ = std::fs::remove_file(&new);
            return None;
        }
    }
    decode(&file, size, size)
}

impl Pics {
    pub fn new() -> Pics {
        let (tx, rx) = channel();
        // (what nobody looked at for two weeks goes)
        std::thread::spawn(|| {
            for f in std::fs::read_dir(folder()).into_iter().flatten().flatten() {
                let old = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d > Duration::from_secs(14 * 86400)));
                if old {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        });
        Pics { have: HashMap::new(), wait: vec![], coming: vec![], tx, rx }
    }
    /// At most `size` pixels wide and high. None: not yet; Some(None): there is none.
    pub fn get(&mut self, url: &str, size: i32) -> Option<Option<Rc<Picture>>> {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return Some(None);
        }
        let k = (url.to_string(), size);
        if let Some(p) = self.have.get(&k) {
            return Some(p.clone());
        }
        if !self.coming.contains(&k) {
            // (what is asked for last is looked at now)
            self.wait.retain(|w| *w != k);
            self.wait.push(k);
        }
        None
    }
    /// The same, but it is not fetched for that.
    pub fn peek(&self, url: &str, size: i32) -> Option<Option<Rc<Picture>>> {
        self.have.get(&(url.to_string(), size)).cloned()
    }
    /// Whether something came.
    pub fn tick(&mut self) -> bool {
        let mut came = false;
        while let Ok((k, p)) = self.rx.try_recv() {
            self.coming.retain(|w| *w != k);
            if self.have.len() >= KEEP {
                self.have.clear();
            }
            self.have.insert(k, p.map(Rc::new));
            came = true;
        }
        while self.coming.len() < AT_ONCE {
            let Some(k) = self.wait.pop() else { break };
            self.coming.push(k.clone());
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let p = fetch(&k.0, k.1);
                let _ = tx.send((k, p));
            });
        }
        if self.wait.len() > 40 {
            self.wait.drain(..self.wait.len() - 40);
        }
        came
    }
    pub fn busy(&self) -> bool {
        !self.coming.is_empty() || !self.wait.is_empty()
    }
    /// Fill `r` with it, its middle; whether it is there.
    pub fn cover(&mut self, c: &mut Canvas, r: Rect, url: &str) -> bool {
        let Some(Some(p)) = self.get(url, r.w.max(r.h) * 2) else { return false };
        let (w, h) = (p.0.max(1), p.1.max(1));
        // as large as needed to fill it
        let (dw, dh) = if w * r.h > h * r.w { (w * r.h / h, r.h) } else { (r.w, h * r.w / w) };
        let old = c.push_clip(r);
        c.stretch(&p.2, p.0, p.1, Rect::new(r.x + (r.w - dw) / 2, r.y + (r.h - dh) / 2, dw, dh));
        c.set_clip(old);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_are_pictures() {
        for b in [&b"\xff\xd8\xff\xe0aaaaaaaaaaaa"[..], b"\x89PNG\r\n\x1a\naaaaaaaa", b"GIF89aaaaaaaaaaaa", b"RIFFaaaaWEBPVP8 ", b"\0\0\0\x1cftypavif\0\0\0\0"] {
            assert!(is_picture(b));
        }
        for b in [&b"#EXTM3U\nfile:///etc/passwd"[..], b"ffconcat version 1.0", b"<svg xmlns=", b"\0\0\0\x1cftypisom\0\0\0\0", b""] {
            assert!(!is_picture(b));
        }
    }

    #[test]
    fn no_other_addresses() {
        let mut p = Pics::new();
        assert!(matches!(p.get("file:///etc/passwd", 40), Some(None)));
        assert!(matches!(p.get("-o/tmp/x", 40), Some(None)));
        assert!(!p.busy());
    }
}
