//! The first program of the little machine that updates Megabyte from macOS
//! (kbupdate-mac). It runs from memory, loads the drivers for the disk and the
//! network, opens Megabyte's partition, runs the update script in it, and
//! switches the machine off. It never touches anything but that partition.
use std::ffi::{c_char, CString};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

extern "C" {
    fn mount(src: *const c_char, target: *const c_char, fstype: *const c_char, flags: u64, data: *const u8) -> i32;
    fn umount2(target: *const c_char, flags: i32) -> i32;
    fn syscall(n: i64, ...) -> i64;
    fn reboot(how: i32) -> i32;
    fn sync();
}
const SYS_FINIT_MODULE: i64 = 273;
const MODULE_INIT_COMPRESSED_FILE: i64 = 4;
const MS_RDONLY: u64 = 1;
const MS_BIND: u64 = 4096;
const MS_REC: u64 = 16384;
const MNT_DETACH: i32 = 2;
const RB_POWER_OFF: i32 = 0x4321fedc;

fn say(t: &str) {
    println!("KBVM {}", t);
}
fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}
fn mnt(src: &str, at: &str, fs: &str, flags: u64, data: &str) -> bool {
    let _ = std::fs::create_dir_all(at);
    let d = c(data);
    unsafe { mount(c(src).as_ptr(), c(at).as_ptr(), c(fs).as_ptr(), flags, if data.is_empty() { std::ptr::null() } else { d.as_ptr() as *const u8 }) == 0 }
}
fn load(path: &str) -> bool {
    let Ok(f) = std::fs::File::open(path) else { return false };
    use std::os::fd::AsRawFd;
    let none = c("");
    // (compressed, as Debian has them; or not)
    let flags = if path.ends_with(".ko") { 0 } else { MODULE_INIT_COMPRESSED_FILE };
    let r = unsafe { syscall(SYS_FINIT_MODULE, f.as_raw_fd() as i64, none.as_ptr(), flags) };
    // (17: it is there already)
    r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(17)
}
fn arg(name: &str) -> Option<String> {
    let cmd = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    cmd.split_whitespace().find_map(|w| w.strip_prefix(&format!("{}=", name)).map(String::from))
}
fn off(code: i32) -> ! {
    say(&format!("exit {}", code));
    unsafe {
        sync();
        let _ = umount2(c("/root").as_ptr(), MNT_DETACH);
        sync();
        reboot(RB_POWER_OFF);
    }
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn main() {
    mnt("devtmpfs", "/dev", "devtmpfs", 0, "");
    mnt("proc", "/proc", "proc", 0, "");
    mnt("sysfs", "/sys", "sysfs", 0, "");
    // what udev would make: bash's <(...) needs /dev/fd, and programs /dev/shm
    for (from, to) in [("/proc/self/fd", "/dev/fd"), ("/proc/self/fd/0", "/dev/stdin"), ("/proc/self/fd/1", "/dev/stdout"), ("/proc/self/fd/2", "/dev/stderr")] {
        let _ = std::os::unix::fs::symlink(from, to);
    }
    mnt("tmpfs", "/dev/shm", "tmpfs", 0, "mode=1777");
    say("started");
    // the drivers, in the order the list gives (each after what it needs)
    for m in std::fs::read_to_string("/modules/order").unwrap_or_default().lines().filter(|l| !l.is_empty()) {
        if !load(&format!("/modules/{}", m)) {
            say(&format!("error the driver {} did not load: {}", m, std::io::Error::last_os_error()));
            off(10);
        }
    }
    // the disk: Megabyte's partition, and nothing else
    let end = Instant::now() + Duration::from_secs(15);
    while !std::path::Path::new("/dev/vda").exists() {
        if Instant::now() > end {
            say("error no disk");
            off(11);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let ro = arg("kbvm.ro").as_deref() == Some("1");
    if !mnt("/dev/vda", "/root", "ext4", if ro { MS_RDONLY } else { 0 }, "") {
        say(&format!("error the partition did not open: {}", std::io::Error::last_os_error()));
        off(12);
    }
    say(if ro { "opened read-only" } else { "opened" });
    // the Mac's boot partition, if it was given: read only, always
    if arg("kbvm.esp").as_deref() == Some("1") {
        let end = Instant::now() + Duration::from_secs(5);
        while !std::path::Path::new("/dev/vdb").exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
        }
        if !mnt("/dev/vdb", "/root/boot/efi", "vfat", MS_RDONLY, "umask=0077") {
            say(&format!("error the boot partition did not open: {}", std::io::Error::last_os_error()));
            off(14);
        }
        say("boot partition opened read-only");
    }
    for (src, at, fs, data) in [("proc", "/root/proc", "proc", ""), ("sysfs", "/root/sys", "sysfs", ""), ("tmpfs", "/root/run", "tmpfs", "mode=755"), ("tmpfs", "/root/tmp", "tmpfs", "size=75%,mode=1777")] {
        mnt(src, at, fs, 0, data);
    }
    mnt("/dev", "/root/dev", "", MS_BIND | MS_REC, "");
    mnt("devpts", "/root/dev/pts", "devpts", 0, "");
    // the script, given to the partition only for this run (in its /run)
    if std::fs::copy("/kbvm.sh", "/root/run/kbvm.sh").is_err() {
        say("error no script");
        off(13);
    }
    let mut cmd = Command::new("/bin/bash");
    cmd.arg("/run/kbvm.sh").env_clear().env("PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin").env("HOME", "/root").env("LANG", "C.UTF-8").env("TERM", "dumb");
    for k in ["kbvm.ro", "kbvm.mode", "kbvm.force"] {
        if let Some(v) = arg(k) {
            cmd.env(k.replace('.', "_").to_uppercase(), v);
        }
    }
    unsafe {
        cmd.pre_exec(|| {
            std::os::unix::fs::chroot("/root")?;
            std::env::set_current_dir("/")
        });
    }
    let code = match cmd.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            say(&format!("error the script did not start: {}", e));
            20
        }
    };
    for at in ["/root/dev/pts", "/root/dev", "/root/tmp", "/root/run", "/root/sys", "/root/proc", "/root/boot/efi"] {
        unsafe { umount2(c(at).as_ptr(), MNT_DETACH) };
    }
    off(code)
}
