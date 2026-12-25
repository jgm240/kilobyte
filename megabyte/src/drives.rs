//! What is plugged in: sticks, memory cards and discs. The kernel is asked for
//! changes, and only then py/drives.py looks what it is.
use crate::sys;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub const HELPER: &str = "/usr/lib/kilobyte/py/drives.py";
const CDROM_DRIVE_STATUS: u64 = 0x5326;

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// stick, data, audio, blank, locked
    pub kind: String,
    pub dev: String,
    pub name: String,
    pub bytes: u64,
    /// Where it is open, or empty.
    pub folder: String,
}
impl Drive {
    pub fn is_disc(&self) -> bool {
        self.dev.starts_with("/dev/sr")
    }
    pub fn icon(&self) -> &'static str {
        if self.is_disc() { "Disc" } else { "USB" }
    }
    /// The same thing (whether it is open or not).
    pub fn same(&self, o: &Drive) -> bool {
        (&self.dev, &self.name, self.bytes, &self.kind) == (&o.dev, &o.name, o.bytes, &o.kind)
    }
    /// The stick or drive a part belongs to.
    pub fn whole(&self) -> &str {
        let d = self.dev.trim_end_matches(|c: char| c.is_ascii_digit());
        if self.is_disc() { &self.dev } else { d.strip_suffix('p').filter(|p| p.ends_with(|c: char| c.is_ascii_digit())).unwrap_or(d) }
    }
}

/// What the desktop saw last (Files shows it as well).
static NOW: Mutex<Vec<Drive>> = Mutex::new(vec![]);
pub fn now() -> Vec<Drive> {
    NOW.lock().map_or(vec![], |v| v.clone())
}
pub fn set(v: Vec<Drive>) {
    if let Ok(mut n) = NOW.lock() {
        *n = v;
    }
}

/// Something that is another when a stick or a disc comes or goes.
pub fn sign() -> String {
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    let mut t = read("/proc/partitions");
    t.extend(read("/proc/self/mountinfo").lines().filter(|l| l.contains(" /media/") || l.contains(" /mnt")).map(|l| format!("{}\n", l)));
    for i in 0..4 {
        let dev = format!("/dev/sr{}", i);
        if Path::new(&dev).exists() {
            // (4: a disc is in it; opened so that nothing moves)
            let is = sys::open_ro(&dev).ok().and_then(|f| sys::ioctl_int(f.as_raw_fd(), CDROM_DRIVE_STATUS, i32::MAX).ok());
            t += &format!("{} {:?}\n", dev, is.map(|n| n == 4));
        }
    }
    t
}

pub fn parse(t: &str) -> Vec<Drive> {
    t.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() == 5 && f[1].starts_with("/dev/")).then(|| Drive { kind: f[0].into(), dev: f[1].into(), name: f[2].into(), bytes: f[3].parse().unwrap_or(0), folder: f[4].into() })
        })
        .collect()
}

/// Ask the helper (this takes a moment: not on the desktop's own time).
pub fn ask(args: &[&str]) -> Result<String, String> {
    let o = Command::new("python3").arg(HELPER).args(args).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let line = |b: &[u8]| String::from_utf8_lossy(b).trim_end_matches('\n').to_string();
    if o.status.success() { Ok(line(&o.stdout)) } else { Err(line(&o.stderr).lines().last().unwrap_or("It did not work.").to_string()) }
}

/// One of its pieces of music: which, from which second, how long.
pub fn tracks(p: &Path) -> Vec<(String, f64, f64)> {
    let o = Command::new("ffprobe").args(["-v", "error", "-f", "libcdio", "-show_chapters", "-of", "csv=p=0:nk=1", "-show_entries", "chapter=start_time,end_time:chapter_tags="]).arg("-i").arg(p).stdin(Stdio::null()).stderr(Stdio::null()).output();
    let t = o.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
    t.lines()
        .filter_map(|l| {
            let mut n = l.split(',').filter_map(|v| v.trim().parse::<f64>().ok());
            Some((n.next()?, n.next()?))
        })
        .filter(|(a, b)| b > a)
        .enumerate()
        .map(|(i, (a, b))| (format!("Track {}", i + 1), a, b - a))
        .collect()
}
/// Is this an audio CD (or its picture, for the tests)?
pub fn is_cd(p: &Path) -> bool {
    p.starts_with("/dev") && p.to_string_lossy().starts_with("/dev/sr") || p.extension().is_some_and(|e| e == "cue")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drives_are_read_and_told_apart() {
        let v = parse("stick\t/dev/sdb1\tHoliday\t8000000000\t\nrubbish\naudio\t/dev/sr0\tAudio CD\t700\t\nstick\t/dev/mmcblk0p2\tCard\t5\t/media/ann/Card\n");
        assert_eq!(v.len(), 3);
        assert_eq!((v[0].whole(), v[1].whole(), v[2].whole()), ("/dev/sdb", "/dev/sr0", "/dev/mmcblk0"));
        assert_eq!((v[0].icon(), v[1].icon()), ("USB", "Disc"));
        assert!(v[0].same(&Drive { folder: "/media/ann/Holiday".into(), ..v[0].clone() }) && !v[0].same(&v[2]));
        assert!(is_cd(Path::new("/dev/sr0")) && !is_cd(Path::new("/dev/sda")) && !is_cd(Path::new("/home/a.mp3")));
        assert!(!sign().is_empty() || !Path::new("/proc/partitions").exists());
    }
}
