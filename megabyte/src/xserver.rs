//! The X server the desktop runs on, on the console somebody logged in on.
use crate::look::{home, no_x, Settings};
use crate::x11::authority;
use std::io::{self, Read};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const XORG: &str = "/usr/bin/Xorg";

/// Not in the noX edition, not if somebody does not want it, and not when the
/// desktop had to be started again: then the simpler way is the safer one.
pub fn wanted() -> bool {
    !no_x() && Path::new(XORG).exists() && console().is_some() && std::env::var_os("KB_MEGABYTE_AGAIN").is_none() && Settings::load().get("on_x", crate::tune::usual("on_x")) == "1"
}

/// The number of the console this runs on.
fn console() -> Option<u32> {
    let t = std::fs::read_link("/proc/self/fd/0").ok()?;
    t.to_str()?.strip_prefix("/dev/tty")?.parse().ok().filter(|n| *n > 0)
}

/// The number of the server's process, for whoever comes after us.
fn note() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(|| home().join(".cache")).join("megabyte-xserver")
}

/// The last desktop may have ended in a hurry, and its X server is still
/// tidying up the screen: not two at once.
pub fn wait_for_the_last() {
    let end = Instant::now() + Duration::from_secs(8);
    let Some(pid) = std::fs::read_to_string(note()).ok().and_then(|t| t.trim().parse::<u32>().ok()) else { return };
    let runs = || std::fs::read_to_string(format!("/proc/{}/comm", pid)).is_ok_and(|c| c.starts_with("Xorg"));
    while runs() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = std::fs::remove_file(note());
}

pub struct Server {
    child: Child,
    dir: PathBuf,
}

/// Start it and set DISPLAY for us and all that is started from here.
pub fn start() -> io::Result<Server> {
    let vt = console().ok_or_else(|| io::Error::other("not on a console"))?;
    let n = (0..60).find(|n| !Path::new(&format!("/tmp/.X{}-lock", n)).exists() && !Path::new(&format!("/tmp/.X11-unix/X{}", n)).exists()).unwrap_or(0);
    let mut cookie = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut cookie)?;
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(|| home().join(".cache"));
    let dir = run.join(format!("megabyte-x{}", std::process::id()));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let auth = dir.join("auth");
    std::fs::write(&auth, authority(&cookie))?;
    let _ = std::fs::create_dir_all(home().join(".cache"));
    let log = std::fs::File::create(home().join(".cache/megabyte-x.log"))?;
    // (it ends when its last program has gone, whatever happens to us)
    let child = Command::new(XORG)
        .args([&format!(":{}", n), &format!("vt{}", vt), "-keeptty", "-nolisten", "tcp", "-background", "none", "-terminate", "-auth"])
        .arg(&auth)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()?;
    let _ = std::fs::write(note(), child.id().to_string());
    let mut s = Server { child, dir };
    let since = Instant::now();
    let there = format!("/tmp/.X11-unix/X{}", n);
    loop {
        if let Ok(Some(e)) = s.child.try_wait() {
            s.end();
            return Err(io::Error::other(format!("it ended at once ({}), see ~/.cache/megabyte-x.log", e)));
        }
        // (only look: whoever calls and hangs up again may be taken for its last
        // program, and it would end)
        if Path::new(&there).exists() {
            break;
        }
        if since.elapsed() > Duration::from_secs(20) {
            s.end();
            return Err(io::Error::other("it does not answer, see ~/.cache/megabyte-x.log"));
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    std::env::set_var("DISPLAY", format!(":{}", n));
    std::env::set_var("XAUTHORITY", &auth);
    std::env::remove_var("WAYLAND_DISPLAY");
    Ok(s)
}

impl Server {
    /// It ends, and the console shows text again.
    pub fn end(mut self) {
        let end = Instant::now() + Duration::from_secs(6);
        // (by itself, now that the desktop has left; or it is asked to)
        let asked = Instant::now() + Duration::from_millis(1200);
        let mut told = false;
        while self.child.try_wait().is_ok_and(|e| e.is_none()) {
            if !told && Instant::now() > asked {
                told = true;
                crate::sys::ask_to_end(&self.child);
            }
            if Instant::now() > end {
                // (it may run as root and be none of ours to stop; it ends when
                // the last program on it does)
                let _ = self.child.kill();
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let _ = std::fs::remove_dir_all(&self.dir);
        let _ = std::fs::remove_file(note());
        std::env::remove_var("DISPLAY");
        std::env::remove_var("XAUTHORITY");
    }
}
