//! See inside: which program a window is, how busy it is, how much memory it
//! takes, what it has open, and whether it talks to the network.
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Info {
    pub name: String,
    pub pid: u32,
    /// Processes that belong to it, this one too.
    pub many: usize,
    /// In KB, without what others use as well.
    pub memory: u64,
    /// Percent of one processor.
    pub busy: u32,
    pub files: Vec<String>,
    pub talks: usize,
    pub command: String,
}

/// All processes at one time.
pub struct Seen {
    when: Instant,
    parent: HashMap<u32, u32>,
    ticks: HashMap<u32, u64>,
    online: HashSet<String>,
}
fn read(p: String) -> String {
    std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}
/// The parent and the time used, from /proc/PID/stat.
fn stat(t: &str) -> Option<(u32, u64)> {
    // (the name is in brackets and may have anything in it)
    let v: Vec<&str> = t.rsplit_once(')')?.1.split_whitespace().collect();
    Some((v.get(1)?.parse().ok()?, v.get(11)?.parse::<u64>().ok()? + v.get(12)?.parse::<u64>().ok()?))
}
/// The sockets that are connected to somewhere else.
fn online(t: &str) -> impl Iterator<Item = String> + '_ {
    t.lines().skip(1).filter_map(|l| {
        let v: Vec<&str> = l.split_whitespace().collect();
        let far = v.get(2)?;
        (*v.get(3)? == "01" && !far.starts_with("0100007F") && !far.starts_with("00000000000000000000000001000000")).then(|| v.get(9).map(|i| i.to_string()))?
    })
}
pub fn see() -> Seen {
    let mut s = Seen { when: Instant::now(), parent: HashMap::new(), ticks: HashMap::new(), online: HashSet::new() };
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        if let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) {
            if let Some((p, t)) = stat(&read(format!("/proc/{}/stat", pid))) {
                s.parent.insert(pid, p);
                s.ticks.insert(pid, t);
            }
        }
    }
    for f in ["tcp", "tcp6"] {
        s.online.extend(online(&read(format!("/proc/net/{}", f))));
    }
    s
}
impl Seen {
    /// A process and all that it started.
    fn family(&self, pid: u32) -> Vec<u32> {
        let mut v = vec![pid];
        let mut i = 0;
        while i < v.len() && v.len() < 400 {
            let mut kids: Vec<u32> = self.parent.iter().filter(|(k, p)| **p == v[i] && !v.contains(k)).map(|(k, _)| *k).collect();
            kids.sort();
            v.extend(kids);
            i += 1;
        }
        v
    }
    /// `alone`: without what it started (the desktop started everything).
    pub fn info(&self, pid: u32, before: Option<&Seen>, alone: bool) -> Option<Info> {
        self.parent.get(&pid)?;
        let all = if alone { vec![pid] } else { self.family(pid) };
        let mut n = Info { pid, many: all.len(), ..Info::default() };
        let mut used = 0;
        for p in &all {
            let m: Vec<u64> = read(format!("/proc/{}/statm", p)).split_whitespace().filter_map(|w| w.parse().ok()).collect();
            if m.len() > 2 {
                n.memory += (m[1] - m[2].min(m[1])) * 4;
            }
            if let (Some(a), Some(b)) = (before.and_then(|b| b.ticks.get(p)), self.ticks.get(p)) {
                used += b.saturating_sub(*a);
            }
            for e in std::fs::read_dir(format!("/proc/{}/fd", p)).into_iter().flatten().flatten() {
                let Ok(to) = std::fs::read_link(e.path()) else { continue };
                let t = to.to_string_lossy().into_owned();
                if let Some(i) = t.strip_prefix("socket:[").and_then(|t| t.strip_suffix(']')) {
                    n.talks += self.online.contains(i) as usize;
                } else if t.starts_with('/') && !["/dev/", "/proc/", "/sys/", "/memfd", "/usr/", "/var/cache/", "/run/", "/etc/"].iter().any(|d| t.starts_with(d)) && !t.ends_with(" (deleted)") && !n.files.contains(&t) {
                    n.files.push(t);
                }
            }
        }
        // (documents first, what a program keeps for itself last)
        n.files.sort_by_key(|f| (f.contains("/."), f.len()));
        if let Some(b) = before {
            let s = (self.when - b.when).as_secs_f32().max(0.05);
            n.busy = (used as f32 / s).round() as u32;
        }
        // what one would call it: the newest that is not a shell
        let name = |p: u32| read(format!("/proc/{}/comm", p)).trim().to_string();
        let shells = ["bash", "sh", "dash", "zsh", "sudo", "script", "kilobyte"];
        let own = all.iter().map(|p| (*p, name(*p))).find(|(_, n)| !shells.contains(&n.as_str())).unwrap_or_else(|| { let p = *all.last().unwrap_or(&pid); (p, name(p)) });
        n.name = own.1;
        n.command = read(format!("/proc/{}/cmdline", own.0)).replace('\0', " ").trim().to_string();
        Some(n)
    }
    pub fn count(&self) -> usize {
        self.parent.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_can_look_into_oneself() {
        assert_eq!(stat("12 (a) b) c) S 7 1 1 0 -1 4194560 1 0 0 0 30 12 0 0 20 0 1 0 5 0 0"), Some((7, 42)));
        let t = "h\n 0: 0100007F:1F90 0100007F:9C40 01 0:0 0:0 0 0 0 111 1\n 1: 0A00A8C0:9C40 5DB8D822:01BB 01 0:0 0:0 0 0 0 222 1\n 2: 0:0 0:0 0A 0:0 0:0 0 0 0 333 1\n";
        assert_eq!(online(t).collect::<Vec<_>>(), ["222"]);
        let f = std::env::temp_dir().join(format!("mb-inside-{}", std::process::id()));
        let _open = std::fs::File::create(&f).unwrap();
        let mut kid = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        let a = see();
        let end = Instant::now() + std::time::Duration::from_millis(250);
        while Instant::now() < end {}
        let b = see();
        let me = b.info(std::process::id(), Some(&a), false).unwrap();
        assert!(me.many > 1 && me.memory > 500 && me.busy > 20 && !me.name.is_empty(), "{:?}", me);
        assert!(me.files.contains(&f.display().to_string()), "{:?}", me.files);
        assert_eq!(b.info(std::process::id(), Some(&a), true).unwrap().many, 1);
        let k = b.info(kid.id(), None, false).unwrap();
        assert!(k.name == "sleep" && k.command == "sleep 5", "{:?}", k);
        assert!(b.info(u32::MAX, None, false).is_none() && b.count() > 1);
        let _ = kid.kill();
        let _ = kid.wait();
        let _ = std::fs::remove_file(f);
    }
}
