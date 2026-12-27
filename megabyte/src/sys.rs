//! The few things the standard library has no words for: ioctls, pseudo
//! terminals, memory maps, poll and signals.
use std::ffi::{c_char, c_int, c_long, c_ulong, c_void, CStr, CString};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PollFd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}
pub const POLLIN: i16 = 1;

extern "C" {
    fn ioctl(fd: c_int, req: c_ulong, ...) -> c_int;
    fn posix_openpt(flags: c_int) -> c_int;
    fn grantpt(fd: c_int) -> c_int;
    fn unlockpt(fd: c_int) -> c_int;
    fn ptsname_r(fd: c_int, buf: *mut c_char, n: usize) -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn poll(fds: *mut PollFd, n: c_ulong, ms: c_int) -> c_int;
    // (a graphics card's memory may lie beyond what 32 bits can count)
    fn mmap64(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn setsid() -> c_int;
    fn killpg(pg: c_int, sig: c_int) -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn tcgetpgrp(fd: c_int) -> c_int;
    fn tcflush(fd: c_int, which: c_int) -> c_int;
    fn signal(sig: c_int, handler: usize) -> usize;
    fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
    fn write(fd: c_int, buf: *const c_void, n: usize) -> isize;
    fn read(fd: c_int, buf: *mut c_void, n: usize) -> isize;
    fn getuid() -> u32;
    fn statvfs64(path: *const c_char, out: *mut c_void) -> c_int;
    fn umask(m: u32) -> u32;
    fn getpgid(pid: c_int) -> c_int;
    fn getsockopt(fd: c_int, level: c_int, what: c_int, out: *mut c_void, n: *mut u32) -> c_int;
    fn recvmsg(fd: c_int, m: *mut Msg, flags: c_int) -> isize;
    fn sendmsg(fd: c_int, m: *const Msg, flags: c_int) -> isize;
    fn prctl(what: c_int, a: c_ulong, ...) -> c_int;
}

const O_RDWR: c_int = 2;
const O_NOCTTY: c_int = 0o400;
const O_NONBLOCK: c_int = 0o4000;
const O_CLOEXEC: c_int = 0o2000000;

pub const SIGHUP: i32 = 1;
pub const SIGINT: i32 = 2;
pub const SIGQUIT: i32 = 3;
pub const SIGKILL: i32 = 9;
pub const SIGUSR1: i32 = 10;
pub const SIGUSR2: i32 = 12;
pub const SIGPIPE: i32 = 13;
pub const SIGTERM: i32 = 15;
pub const SIGCHLD: i32 = 17;
pub const SIGCONT: i32 = 18;
/// (the kernel's signals for switching consoles: any two that are free)
pub const SIG_LEAVE: i32 = 40;
pub const SIG_ENTER: i32 = 41;

fn check(r: c_int) -> io::Result<c_int> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

pub fn uid() -> u32 {
    unsafe { getuid() }
}

/// Files made by `f` are for this user only.
pub fn private<T>(f: impl FnOnce() -> T) -> T {
    let old = unsafe { umask(0o077) };
    let r = f();
    unsafe { umask(old) };
    r
}

/// An ioctl whose argument is a structure.
pub fn ioctl_ref<T>(fd: RawFd, req: u64, arg: &mut T) -> io::Result<i32> {
    check(unsafe { ioctl(fd, req as c_ulong, arg as *mut T) })
}

pub fn ioctl_int(fd: RawFd, req: u64, arg: i32) -> io::Result<i32> {
    check(unsafe { ioctl(fd, req as c_ulong, arg as c_long) })
}

pub fn wait_for(fds: &mut [PollFd], ms: i32) -> bool {
    unsafe { poll(fds.as_mut_ptr(), fds.len() as c_ulong, ms) > 0 }
}

/// Read what is there; None at the end (or when the other side is gone).
pub fn read_some(fd: RawFd, buf: &mut [u8]) -> Option<usize> {
    let n = unsafe { read(fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
    if n > 0 {
        return Some(n as usize);
    }
    if n < 0 {
        let e = io::Error::last_os_error();
        if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) {
            return Some(0);
        }
    }
    None
}

/// As much of `buf` as fits now.
pub fn write_some(fd: RawFd, buf: &[u8]) -> io::Result<usize> {
    let n = unsafe { write(fd, buf.as_ptr() as *const c_void, buf.len()) };
    if n >= 0 {
        return Ok(n as usize);
    }
    let e = io::Error::last_os_error();
    if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) { Ok(0) } else { Err(e) }
}

pub fn flush_input(fd: RawFd) {
    unsafe { tcflush(fd, 0) };
}

// --- a file as memory ---------------------------------------------------------
pub struct Map {
    p: *mut u8,
    pub len: usize,
}

impl Map {
    pub fn new(fd: RawFd, len: usize, write: bool) -> io::Result<Map> {
        Map::at(fd, len, write, 0)
    }
    pub fn at(fd: RawFd, len: usize, write: bool, offset: u64) -> io::Result<Map> {
        let p = unsafe { mmap64(std::ptr::null_mut(), len, if write { 3 } else { 1 }, 1, fd, offset as i64) };
        if p as isize == -1 { Err(io::Error::last_os_error()) } else { Ok(Map { p: p as *mut u8, len }) }
    }
    pub fn write(&mut self, at: usize, d: &[u8]) {
        if at + d.len() <= self.len {
            unsafe { std::ptr::copy_nonoverlapping(d.as_ptr(), self.p.add(at), d.len()) }
        }
    }
    /// Copied out, as another program may change it at any time.
    pub fn read(&self, at: usize, d: &mut [u8]) -> bool {
        if at + d.len() > self.len {
            return false;
        }
        unsafe { std::ptr::copy_nonoverlapping(self.p.add(at), d.as_mut_ptr(), d.len()) }
        true
    }
    /// A row of pixels.
    pub fn row(&self, at: usize, d: &mut [u32]) {
        if at + d.len() * 4 <= self.len {
            unsafe { std::ptr::copy_nonoverlapping(self.p.add(at), d.as_mut_ptr() as *mut u8, d.len() * 4) }
            d.iter_mut().for_each(|p| *p &= 0xffffff);
        }
    }
    pub fn u32(&self, at: usize) -> u32 {
        if at + 4 > self.len { 0 } else { unsafe { std::ptr::read_volatile(self.p.add(at) as *const u32) } }
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        unsafe { munmap(self.p as *mut c_void, self.len) };
    }
}

// --- signals, as bytes in a pipe -------------------------------------------------
static SIGNAL_PIPE: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_signal(sig: c_int) {
    let b = [sig as u8];
    unsafe { write(SIGNAL_PIPE.load(Ordering::Relaxed), b.as_ptr() as *const c_void, 1) };
}

/// From now on these signals can be read (one byte each) from the result.
pub fn catch(signals: &[i32]) -> io::Result<OwnedFd> {
    let mut fds = [0; 2];
    check(unsafe { pipe2(fds.as_mut_ptr(), O_CLOEXEC | O_NONBLOCK) })?;
    SIGNAL_PIPE.store(fds[1], Ordering::Relaxed);
    for s in signals {
        unsafe { signal(*s, on_signal as extern "C" fn(c_int) as usize) };
    }
    unsafe { signal(SIGPIPE, 1) }; // ignored
    Ok(unsafe { OwnedFd::from_raw_fd(fds[0]) })
}

// --- programs ------------------------------------------------------------------
const TIOCSWINSZ: u64 = 0x5414;
const TIOCSCTTY: u64 = 0x540E;

/// A program with a terminal of its own.
pub struct Pty {
    pub fd: OwnedFd,
    pub child: Child,
}

impl Pty {
    pub fn spawn(argv: &[String], env: &[(String, String)], drop: &[&str], cwd: Option<&str>, cols: u16, rows: u16) -> io::Result<Pty> {
        let prog = argv.first().ok_or(io::ErrorKind::InvalidInput)?;
        let master = unsafe { OwnedFd::from_raw_fd(check(posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC | O_NONBLOCK))?) };
        let fd = master.as_raw_fd();
        let mut name = [0 as c_char; 64];
        let slave = unsafe {
            check(grantpt(fd))?;
            check(unlockpt(fd))?;
            if ptsname_r(fd, name.as_mut_ptr(), name.len()) != 0 {
                return Err(io::Error::last_os_error());
            }
            OwnedFd::from_raw_fd(check(open(CStr::from_ptr(name.as_ptr()).as_ptr(), O_RDWR | O_NOCTTY | O_CLOEXEC))?)
        };
        resize(fd, cols, rows);
        let mut c = Command::new(prog);
        c.args(&argv[1..]).envs(env.iter().map(|(k, v)| (k, v)));
        for k in drop {
            c.env_remove(k);
        }
        if let Some(d) = cwd.filter(|d| std::path::Path::new(d).is_dir()) {
            c.current_dir(d);
        }
        c.stdin(Stdio::from(slave.try_clone()?)).stdout(Stdio::from(slave.try_clone()?)).stderr(Stdio::from(slave));
        unsafe {
            c.pre_exec(|| {
                usual_signals();
                check(setsid())?;
                check(ioctl(0, TIOCSCTTY as c_ulong, 0 as c_long))?;
                Ok(())
            });
        }
        let child = c.spawn()?;
        Ok(Pty { fd: master, child })
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        resize(self.fd.as_raw_fd(), cols, rows);
    }

    /// Send a signal to what runs in the foreground of the terminal and to
    /// the program it was opened with.
    pub fn signal(&self, sig: i32) {
        let pid = self.child.id() as c_int;
        unsafe {
            let fg = tcgetpgrp(self.fd.as_raw_fd());
            if fg > 1 && fg != pid {
                killpg(fg, sig);
            }
            killpg(pid, sig);
        }
    }
}

fn resize(fd: RawFd, cols: u16, rows: u16) {
    let mut ws = [rows, cols, cols * 8, rows * 16];
    let _ = ioctl_ref(fd, TIOCSWINSZ, &mut ws);
}

/// Children get the signals as they were before we caught them.
fn usual_signals() {
    for s in [SIGHUP, SIGINT, SIGQUIT, SIGUSR1, SIGUSR2, SIGPIPE, SIGTERM, SIGCHLD, SIG_LEAVE, SIG_ENTER] {
        unsafe { signal(s, 0) };
    }
}

/// Ask a program to end (it can still finish what it writes).
pub fn end(pid: i32) {
    if pid > 1 {
        unsafe { kill(pid, SIGTERM) };
    }
}

/// Run something in the background, with nothing to read or say.
pub fn quiet(argv: &[&str], env: &[(String, String)]) -> io::Result<Child> {
    let mut c = Command::new(argv[0]);
    c.args(&argv[1..]).envs(env.iter().map(|(k, v)| (k, v)));
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        c.pre_exec(|| {
            usual_signals();
            setsid();
            Ok(())
        });
    }
    c.spawn()
}

/// The same, but it ends when the desktop does, and what it says goes to `log`.
pub fn tied(argv: &[String], env: &[(String, String)], drop: &[&str], log: &std::path::Path) -> io::Result<Child> {
    let said = std::fs::OpenOptions::new().create(true).append(true).open(log)?;
    let mut c = Command::new(argv.first().ok_or(io::ErrorKind::InvalidInput)?);
    c.args(&argv[1..]).envs(env.iter().map(|(k, v)| (k, v)));
    for k in drop {
        c.env_remove(k);
    }
    c.stdin(Stdio::null()).stdout(said.try_clone()?).stderr(said);
    unsafe {
        c.pre_exec(|| {
            usual_signals();
            setsid();
            prctl(1, SIGTERM as c_ulong); // (when its parent dies)
            Ok(())
        });
    }
    c.spawn()
}

/// End a program of `tied` with all it started: kindly, then not. Beside.
pub fn end_group(mut c: Child) {
    let pid = c.id() as c_int;
    unsafe { killpg(pid, SIGTERM) };
    std::thread::spawn(move || {
        for _ in 0..30 {
            if c.try_wait().is_ok_and(|e| e.is_some()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        unsafe { killpg(pid, SIGKILL) };
        let _ = c.wait();
    });
}

// --- between programs ------------------------------------------------------------
#[repr(C)]
struct Iov {
    at: *mut c_void,
    n: usize,
}
#[repr(C)]
struct Msg {
    name: *mut c_void,
    name_n: u32,
    iov: *mut Iov,
    iov_n: usize,
    control: *mut c_void,
    control_n: usize,
    flags: c_int,
}
/// At most so many open files come along with one piece.
const FILES: usize = 28;
const WORD: usize = std::mem::size_of::<usize>();
/// The head of a control message: its length, and two numbers.
const HEAD: usize = (WORD + 8).div_ceil(WORD) * WORD;

/// Who is at the other end of a socket: the process and its user.
pub fn peer(fd: RawFd) -> Option<(i32, u32)> {
    let (mut v, mut n) = ([0i32; 3], 12u32);
    let r = unsafe { getsockopt(fd, 1, 17, v.as_mut_ptr() as *mut c_void, &mut n) };
    (r == 0 && n == 12 && v[0] > 0).then_some((v[0], v[1] as u32))
}
/// A program and what it starts belong together: the number of the group.
pub fn group(pid: i32) -> i32 {
    unsafe { getpgid(pid) }
}
/// Read what comes, and the open files that come along.
pub fn receive_with(fd: RawFd, buf: &mut [u8]) -> io::Result<(usize, Vec<OwnedFd>)> {
    let mut control = [0usize; (HEAD + FILES * 4) / WORD + 2];
    let mut iov = Iov { at: buf.as_mut_ptr() as *mut c_void, n: buf.len() };
    let mut m = Msg { name: std::ptr::null_mut(), name_n: 0, iov: &mut iov, iov_n: 1, control: control.as_mut_ptr() as *mut c_void, control_n: std::mem::size_of_val(&control), flags: 0 };
    let n = loop {
        let n = unsafe { recvmsg(fd, &mut m, 0x4000_0000) }; // (closed for programs that are started)
        if n >= 0 {
            break n as usize;
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    };
    let b: &[u8] = unsafe { std::slice::from_raw_parts(control.as_ptr() as *const u8, m.control_n.min(std::mem::size_of_val(&control))) };
    let int = |i: usize| b.get(i..i + 4).map_or(0, |v| i32::from_ne_bytes([v[0], v[1], v[2], v[3]]));
    let mut files = vec![];
    // (only one kind is ever sent here: open files)
    if b.len() >= HEAD && int(WORD) == 1 && int(WORD + 4) == 1 {
        let len = control[0].min(b.len());
        files = (HEAD..len).step_by(4).filter(|i| i + 4 <= len).map(|i| unsafe { OwnedFd::from_raw_fd(int(i)) }).collect();
    }
    Ok((n, files))
}
/// Send all of `d`, with these open files.
pub fn send_with(fd: RawFd, d: &[u8], files: &[RawFd]) -> io::Result<()> {
    let (mut at, mut files) = (0, &files[..files.len().min(FILES)]);
    while at < d.len() {
        let mut control = [0usize; (HEAD + FILES * 4) / WORD + 2];
        let len = HEAD + files.len() * 4;
        if !files.is_empty() {
            control[0] = len;
            let b = unsafe { std::slice::from_raw_parts_mut(control.as_mut_ptr() as *mut u8, std::mem::size_of_val(&control)) };
            for (i, v) in [1, 1].iter().enumerate() {
                b[WORD + i * 4..WORD + i * 4 + 4].copy_from_slice(&i32::to_ne_bytes(*v));
            }
            for (i, f) in files.iter().enumerate() {
                b[HEAD + i * 4..HEAD + i * 4 + 4].copy_from_slice(&f.to_ne_bytes());
            }
        }
        let mut iov = Iov { at: d[at..].as_ptr() as *mut c_void, n: d.len() - at };
        let m = Msg { name: std::ptr::null_mut(), name_n: 0, iov: &mut iov, iov_n: 1, control: if files.is_empty() { std::ptr::null_mut() } else { control.as_mut_ptr() as *mut c_void }, control_n: if files.is_empty() { 0 } else { len.div_ceil(WORD) * WORD }, flags: 0 };
        let n = unsafe { sendmsg(fd, &m, 0x4000) }; // (an error, not a signal, if nobody is there)
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        at += n as usize;
        files = &[];
    }
    Ok(())
}
/// Everything from one to the other, until the first one ends.
pub fn pass_on(from: RawFd, to: RawFd) -> io::Result<()> {
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let (n, files) = receive_with(from, &mut buf)?;
        if n == 0 {
            return Ok(());
        }
        send_with(to, &buf[..n], &files.iter().map(|f| f.as_raw_fd()).collect::<Vec<_>>())?;
    }
}

/// SIGTERM.
pub fn ask_to_end(c: &Child) {
    unsafe { kill(c.id() as c_int, SIGTERM) };
}

/// Nobody waits for it; it is still cleared away when it ends.
pub fn forget(mut c: Child) {
    std::thread::spawn(move || c.wait());
}

/// A program on this console itself (its signals are its own business).
pub fn on_console(argv: &[String], cwd: Option<&str>, env: &[(String, String)], drop: &[&str]) -> io::Result<i32> {
    let mut c = Command::new(argv.first().ok_or(io::ErrorKind::InvalidInput)?);
    c.args(&argv[1..]).envs(env.iter().map(|(k, v)| (k, v)));
    for k in drop {
        c.env_remove(k);
    }
    if let Some(d) = cwd.filter(|d| std::path::Path::new(d).is_dir()) {
        c.current_dir(d);
    }
    unsafe {
        c.pre_exec(|| {
            usual_signals();
            Ok(())
        });
    }
    Ok(c.status()?.code().unwrap_or(1))
}

pub fn open_rw(path: &str) -> io::Result<OwnedFd> {
    let p = CString::new(path)?;
    Ok(unsafe { OwnedFd::from_raw_fd(check(open(p.as_ptr(), O_RDWR | O_CLOEXEC | O_NONBLOCK | O_NOCTTY))?) })
}

/// Bytes that are left for files where this folder is.
pub fn room(p: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let p = CString::new(p.as_os_str().as_bytes()).ok()?;
    let mut b = [0u64; 32];
    (unsafe { statvfs64(p.as_ptr(), b.as_mut_ptr() as *mut c_void) } == 0).then_some(())?;
    // (its first two numbers are as long as a pointer: the size of a block, and
    // that of the pieces that are counted; then all, free, and free for people)
    let (piece, free) = if cfg!(target_pointer_width = "64") { (b[1], b[4]) } else { (b[0] >> 32, b[3]) };
    piece.checked_mul(free)
}

pub fn open_ro(path: &str) -> io::Result<OwnedFd> {
    let p = CString::new(path)?;
    Ok(unsafe { OwnedFd::from_raw_fd(check(open(p.as_ptr(), O_CLOEXEC | O_NONBLOCK | O_NOCTTY))?) })
}

// --- the time here ----------------------------------------------------------------
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Tm {
    pub sec: c_int,
    pub min: c_int,
    pub hour: c_int,
    pub day: c_int,
    /// 0 is January.
    pub month: c_int,
    /// Since 1900.
    pub year: c_int,
    /// 0 is Sunday.
    pub weekday: c_int,
    yearday: c_int,
    dst: c_int,
    rest: [c_long; 4],
}

extern "C" {
    fn tzset();
    fn localtime_r(t: *const i64, tm: *mut Tm) -> *mut Tm;
}

pub fn now() -> Tm {
    at(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))
}
/// A time (seconds since 1970) as the clocks here show it.
pub fn at(t: i64) -> Tm {
    let mut tm = Tm::default();
    unsafe {
        tzset();
        localtime_r(&t, &mut tm);
    }
    tm
}
