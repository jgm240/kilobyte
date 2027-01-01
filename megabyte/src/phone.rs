//! From My Phone: photos and files from a phone, and to it, without an app or an
//! account. While this window is open, the computer has a small page of its own
//! on this network; the QR code leads the phone there. Only who has seen the
//! code knows the address, and it is a new one every time.
use crate::apps::{answered, asking, Asking};
use crate::gfx::{fit, mix, Canvas, Rect};
use crate::icons;
use crate::keys::{Key, Sym};
use crate::look::{home, Look};
use crate::natives::{button, meter, size_text, Ask, Mouse, Native};
use crate::qr;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LARGEST: u64 = 8 << 30;
/// As many phones (or tabs) at once.
const AT_ONCE: usize = 8;

/// A file on its way, or here.
#[derive(Clone, Debug)]
struct Coming {
    name: String,
    size: u64,
    got: u64,
    path: Option<PathBuf>,
    failed: bool,
}
#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    busy: AtomicUsize,
    seen: AtomicBool,
    coming: Mutex<Vec<Coming>>,
    /// What the phone may fetch.
    offers: Mutex<Vec<PathBuf>>,
}

/// This computer's address on the network. (Nothing is sent: it only asks which
/// way that would go.)
pub fn address() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let a = s.local_addr().ok()?.ip();
    (!a.is_loopback() && !a.is_unspecified()).then(|| a.to_string())
}
/// Something nobody guesses.
pub fn secret(n: usize) -> String {
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut b = vec![0u8; n];
    if std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        return String::new();
    }
    b.iter().map(|x| LETTERS[*x as usize % 32] as char).collect()
}
/// A name from the network as a file name here.
pub fn tidy(name: &str) -> String {
    let n = name.rsplit(['/', '\\']).next().unwrap_or("");
    let n: String = n.chars().filter(|c| !c.is_control() && !"\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}".contains(*c)).take(120).collect();
    let n = n.trim().trim_start_matches('.').to_string();
    if n.is_empty() { "file".into() } else { n }
}
fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(x), Some(y)) => { out.push(x << 4 | y); i += 3; }
            (c, ..) => { out.push(c); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn quote(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{:02X}", b) }).collect()
}
fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
/// Photos to the photos, songs to the songs.
pub fn folder_for(name: &str) -> PathBuf {
    let d = match icons::file_kind(name, false) { "image" => "Pictures", "audio" => "Music", "video" => "Videos", _ if name.to_lowercase().ends_with(".heic") => "Pictures", _ => "Downloads" };
    home().join(d)
}
/// A path nothing is at yet.
pub fn unused(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').filter(|(s, _)| !s.is_empty()).map_or((name, String::new()), |(s, e)| (s, format!(".{}", e)));
    let mut p = dir.join(name);
    let mut n = 2;
    while p.exists() || p.with_file_name(format!("{}.part", p.file_name().unwrap_or_default().to_string_lossy())).exists() {
        p = dir.join(format!("{} ({}){}", stem, n, ext));
        n += 1;
    }
    p
}

const PAGE: &str = r##"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>To the computer</title>
<style>body{margin:0;padding:24px 18px;background:#201d35;color:#f6ecd9;font:18px/1.45 system-ui,sans-serif}h1{margin:0 0 4px;font-size:26px}p{margin:0 0 18px;color:#a79fc4}
label,a.f{display:block;padding:20px;margin:0 0 12px;border-radius:12px;background:#ff7a59;color:#2a0f14;text-align:center;font-weight:600;text-decoration:none}a.f{background:#2d2a47;color:#f6ecd9;text-align:left;font-weight:400}
input{position:absolute;opacity:0;width:1px;height:1px}li{list-style:none;margin:0 0 10px;padding:12px 14px;border-radius:10px;background:#2d2a47;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}ul{padding:0}
i{display:block;height:6px;margin-top:8px;border-radius:3px;background:#ff7a59;width:0}h2{font-size:18px;margin:26px 0 10px}</style>
<h1>@HOST@</h1><p>What you choose goes straight to this computer, over your own network.</p>
<label>Choose photos or files<input type="file" multiple id="f"></label><ul id="l"></ul>@OFFERS@
<script>var q=[],b=0;document.getElementById("f").onchange=function(){for(var i=0;i<this.files.length;i++)add(this.files[i]);this.value=""};
function add(f){var li=document.createElement("li");li.textContent=f.name;var bar=document.createElement("i");li.appendChild(bar);document.getElementById("l").prepend(li);q.push([f,li,bar]);next()}
function next(){if(b||!q.length)return;b=1;var j=q.shift(),x=new XMLHttpRequest();x.open("POST","up?name="+encodeURIComponent(j[0].name));
x.upload.onprogress=function(e){j[2].style.width=100*e.loaded/Math.max(1,e.total)+"%"};
x.onloadend=function(){j[2].style.width="100%";if(x.status==200){j[1].firstChild.data="✓ "+j[0].name}else{j[2].style.background="#e0455a";j[1].firstChild.data=(x.status==507?"No room: ":"Did not work: ")+j[0].name}b=0;next()};x.send(j[0])}</script></html>"##;

fn serve(mut s: TcpStream, word: &str, all: &Shared) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    s.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut r = BufReader::new(s.try_clone()?);
    let line = |r: &mut BufReader<TcpStream>| -> std::io::Result<String> {
        let mut l = vec![];
        r.by_ref().take(8192).read_until(b'\n', &mut l)?;
        Ok(String::from_utf8_lossy(&l).trim_end().to_string())
    };
    let first = line(&mut r)?;
    let mut size = 0u64;
    let mut wait = false;
    for _ in 0..100 {
        let l = line(&mut r)?;
        if l.is_empty() {
            break;
        }
        let (k, v) = l.split_once(':').unwrap_or((&l, ""));
        match k.to_ascii_lowercase().as_str() {
            "content-length" => size = v.trim().parse().unwrap_or(u64::MAX),
            "expect" => wait = true,
            _ => {}
        }
    }
    let answer = |s: &mut TcpStream, code: &str, kind: &str, more: &str, body: &[u8]| -> std::io::Result<()> {
        write!(s, "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{}\r\n", code, kind, body.len(), more)?;
        s.write_all(body)
    };
    let mut w = first.split(' ');
    let (how, path) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
    // without the word in the address there is nothing here
    let start = format!("/{}/", word);
    let Some(rest) = path.strip_prefix(&start).filter(|_| word.len() >= 8) else {
        return answer(&mut s, "404 Not Found", "text/plain", "", b"Nothing here.");
    };
    all.seen.store(true, Ordering::Relaxed);
    if how == "GET" && rest.is_empty() {
        let offers = all.offers.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut o = String::new();
        if !offers.is_empty() {
            o.push_str("<h2>For your phone</h2>");
            for (i, p) in offers.iter().enumerate() {
                o.push_str(&format!("<a class=\"f\" href=\"get/{}\">{}</a>", i, html(&p.file_name().unwrap_or_default().to_string_lossy())));
            }
        }
        let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
        let page = PAGE.replace("@HOST@", &html(&format!("To {}", host.trim()))).replace("@OFFERS@", &o);
        return answer(&mut s, "200 OK", "text/html; charset=utf-8", "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'\r\n", page.as_bytes());
    }
    if let Some(p) = rest.strip_prefix("get/").filter(|_| how == "GET").and_then(|n| n.parse::<usize>().ok()).and_then(|n| all.offers.lock().unwrap_or_else(|e| e.into_inner()).get(n).cloned()) {
        let mut f = std::fs::File::open(&p)?;
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", f.metadata()?.len(), quote(&name))?;
        std::io::copy(&mut f, &mut s)?;
        return Ok(());
    }
    let Some(name) = rest.strip_prefix("up?name=").filter(|_| how == "POST") else {
        return answer(&mut s, "404 Not Found", "text/plain", "", b"Nothing here.");
    };
    let name = tidy(&unquote(name));
    let dir = folder_for(&name);
    std::fs::create_dir_all(&dir)?;
    if size > LARGEST || room(&dir) < size.saturating_add(200 << 20) {
        return answer(&mut s, "507 Insufficient Storage", "text/plain", "", b"No room.");
    }
    if wait {
        s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    let (n, path) = {
        let mut v = all.coming.lock().unwrap_or_else(|e| e.into_inner());
        v.push(Coming { name: name.clone(), size, got: 0, path: None, failed: false });
        (v.len() - 1, unused(&dir, &name))
    };
    let part = path.with_file_name(format!("{}.part", path.file_name().unwrap_or_default().to_string_lossy()));
    let mut get = || -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&part)?;
        let mut b = vec![0u8; 1 << 16];
        let mut got = 0;
        while got < size {
            let most = b.len().min((size - got) as usize);
            let k = r.read(&mut b[..most])?;
            if k == 0 || all.stop.load(Ordering::Relaxed) {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            f.write_all(&b[..k])?;
            got += k as u64;
            all.coming.lock().unwrap_or_else(|e| e.into_inner())[n].got = got;
        }
        std::fs::rename(&part, &path)
    };
    let ok = get();
    {
        let mut v = all.coming.lock().unwrap_or_else(|e| e.into_inner());
        v[n].failed = ok.is_err();
        v[n].path = ok.is_ok().then(|| path.clone());
    }
    match ok {
        Ok(()) => answer(&mut s, "200 OK", "text/plain", "", b"ok"),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            let _ = answer(&mut s, "500 Internal Server Error", "text/plain", "", b"no");
            Err(e)
        }
    }
}
/// Free bytes where that folder is.
fn room(p: &Path) -> u64 {
    let o = std::process::Command::new("df").args(["-P", "-k"]).arg(p).stderr(std::process::Stdio::null()).output();
    let t = o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let v: Vec<u64> = t.lines().last().unwrap_or("").split_whitespace().filter_map(|w| w.parse().ok()).collect();
    v.get(2).map_or(u64::MAX, |k| k * 1024)
}

pub struct Phone {
    all: Arc<Shared>,
    url: String,
    code: Option<Vec<Vec<bool>>>,
    error: String,
    told: usize,
    shown: (usize, u64, bool),
    ask: Option<Asking>,
    asks: Vec<Ask>,
    began: Instant,
}
const SIDE: i32 = 306;

impl Phone {
    pub fn new(path: Option<&Path>) -> Phone {
        let mut p = Phone { all: Arc::new(Shared::default()), url: String::new(), code: None, error: String::new(), told: 0, shown: (0, 0, false), ask: None, asks: vec![], began: Instant::now() };
        p.begin(address());
        if let Some(f) = path {
            p.offer(f.to_path_buf());
        }
        p
    }
    fn begin(&mut self, address: Option<String>) {
        let Some(a) = address else {
            self.error = "This computer is not on a network. Connect it to your Wi-Fi first.".into();
            return;
        };
        let word = secret(10);
        let l = TcpListener::bind("0.0.0.0:0").and_then(|l| l.set_nonblocking(true).map(|_| l));
        let (Ok(l), false) = (l, word.is_empty()) else {
            self.error = "The network cannot be used just now.".into();
            return;
        };
        self.url = format!("http://{}:{}/{}/", a, l.local_addr().map_or(0, |a| a.port()), word);
        self.code = qr::code(&self.url);
        let all = self.all.clone();
        std::thread::spawn(move || {
            while !all.stop.load(Ordering::Relaxed) {
                match l.accept() {
                    Ok((s, _)) if all.busy.load(Ordering::Relaxed) < AT_ONCE => {
                        let _ = s.set_nonblocking(false);
                        let (all, word) = (all.clone(), word.clone());
                        all.busy.fetch_add(1, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            let _ = serve(s, &word, &all);
                            all.busy.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(60)),
                }
            }
        });
    }
    fn list(&self) -> Vec<Coming> {
        self.all.coming.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn offer(&mut self, p: PathBuf) {
        if p.is_file() {
            let mut v = self.all.offers.lock().unwrap_or_else(|e| e.into_inner());
            if !v.contains(&p) {
                v.push(p);
            }
        }
    }
    fn send_box(r: Rect) -> Rect {
        Rect::new(r.x + SIDE + 16, r.bottom() - 48, 170, 34)
    }
    fn open_box(r: Rect) -> Rect {
        Rect::new(r.x + SIDE + 196, r.bottom() - 48, 150, 34)
    }
}
impl Drop for Phone {
    fn drop(&mut self) {
        self.all.stop.store(true, Ordering::Relaxed);
    }
}

impl Native for Phone {
    fn title(&self) -> String {
        "From My Phone".into()
    }
    fn size(&self) -> (i32, i32) {
        (720, 440)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let q = Rect::new(r.x + 18, r.y + 18, SIDE - 24, SIDE - 24);
        c.chip(q, 0xffffff);
        if let Some(m) = &self.code {
            // (cameras want a white margin of four)
            let n = q.w / (m.len() as i32 + 8);
            let o = (q.w - n * m.len() as i32) / 2;
            for (y, row) in m.iter().enumerate() {
                for (x, _) in row.iter().enumerate().filter(|(_, d)| **d) {
                    c.fill(Rect::new(q.x + o + x as i32 * n, q.y + o + y as i32 * n, n, n), 0x16121c);
                }
            }
        } else {
            icons::draw(c, q.x + q.w / 2 - 48, q.y + q.h / 2 - 48, 6, "mb:phone", "", "");
        }
        for (i, t) in crate::gfx::wrap(if self.url.is_empty() { "" } else { &self.url }, SIDE - 24).iter().enumerate() {
            c.text_center(Rect::new(q.x, q.bottom() + 8 + 17 * i as i32, q.w, 18), t, l.dim);
        }
        let x = r.x + SIDE + 16;
        let w = r.right() - x - 16;
        if !self.error.is_empty() {
            for (i, t) in crate::gfx::wrap(&self.error, w).iter().enumerate() {
                c.text(x, r.y + 24 + 18 * i as i32, t, l.text);
            }
            return;
        }
        let v = self.list();
        let seen = self.all.seen.load(Ordering::Relaxed);
        c.text_big(x, r.y + 16, if v.is_empty() && !seen { "Point your phone here" } else if v.is_empty() { "Your phone is here" } else { "From your phone" }, l.text, 2);
        let more = if v.is_empty() && !seen { "Open the camera of your phone and point it at the pattern. Phone and computer have to be in the same network." } else if v.is_empty() { "Now choose photos or files on it. They go to Pictures, Music, Videos or Downloads." } else { "" };
        for (i, t) in crate::gfx::wrap(more, w).iter().enumerate() {
            c.text(x, r.y + 56 + 18 * i as i32, t, l.dim);
        }
        for (i, k) in v.iter().rev().enumerate().take(((r.h - 130) / 46).max(1) as usize) {
            let q = Rect::new(x, r.y + 56 + 46 * i as i32, w, 42);
            c.chip(q, mix(l.panel, l.text, 22));
            icons::draw(c, q.x + 6, q.y + 5, 2, icons::file_kind(&k.name, false), "", "");
            crate::words::raw(|| c.text_fit(q.x + 46, q.y + 4, q.w - 56, &k.name, l.text));
            if k.path.is_some() || k.failed {
                let t = if k.failed { "It did not arrive whole".to_string() } else { format!("{}, in {}", size_text(k.size), k.path.as_ref().and_then(|p| p.parent()).and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy()) };
                c.text_fit(q.x + 46, q.y + 21, q.w - 56, &t, if k.failed { 0xe0455a } else { l.dim });
            } else {
                meter(c, Rect::new(q.x + 46, q.y + 23, q.w - 60, 14), (k.got * 1000 / k.size.max(1)) as i32, 1000, l);
            }
        }
        button(c, Phone::send_box(r), "Send to the phone…", l, false);
        if v.iter().any(|k| k.path.is_some()) {
            button(c, Phone::open_box(r), "Show the last one", l, true);
        }
        let n = self.all.offers.lock().unwrap_or_else(|e| e.into_inner()).len();
        if n > 0 {
            c.text_fit(x, r.bottom() - 70, w, &format!("{} waiting on the phone's page. Load the page again to see {}.", if n == 1 { "One file is".to_string() } else { format!("{} files are", n) }, if n == 1 { "it" } else { "them" }), l.accent);
        }
        if let Some(a) = &mut self.ask {
            a.form.draw(c, r, l);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.key(k);
            self.done();
            return used;
        }
        match k.sym {
            Sym::Esc => self.asks.push(Ask::Close),
            Sym::Char('s') => self.ask = asking("send", &["--title", "Send to the phone", "--fselect", &format!("{}/", home().display()), "12", "60"]),
            Sym::Enter => self.last(),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.done();
            return used;
        }
        let q = Rect::new(0, 0, r.w, r.h);
        if m != Mouse::Down(1) || !self.error.is_empty() {
            return false;
        }
        if Phone::send_box(q).contains(x, y) {
            return self.key(&Key::plain(Sym::Char('s')));
        }
        if Phone::open_box(q).contains(x, y) {
            self.last();
        }
        true
    }
    fn tick(&mut self) -> bool {
        let v = self.list();
        // one note when all of them are there
        let here = v.iter().filter(|k| k.path.is_some()).count();
        if here > self.told && v.iter().all(|k| k.path.is_some() || k.failed) {
            let n = here - self.told;
            self.told = here;
            let name = v.iter().rev().find(|k| k.path.is_some()).map_or(String::new(), |k| k.name.clone());
            self.asks.push(Ask::Tell("From your phone".into(), if n == 1 { format!("{} is here.", fit(&name, 200)) } else { format!("{} files are here.", n) }));
        }
        let now = (v.len(), v.iter().map(|k| k.got >> 16).sum::<u64>() + here as u64, self.all.seen.load(Ordering::Relaxed));
        let new = now != self.shown;
        self.shown = now;
        // (the network came back)
        if !self.error.is_empty() && self.began.elapsed() > Duration::from_secs(4) {
            self.began = Instant::now();
            if let a @ Some(_) = address() {
                self.error.clear();
                self.begin(a);
                return true;
            }
        }
        new || self.ask.as_mut().is_some_and(|a| a.form.tick())
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn open(&mut self, p: &Path) -> bool {
        self.offer(p.to_path_buf());
        true
    }
    fn dump(&self) -> String {
        format!("{} {} {:?} {:?}", self.url, self.error, self.list(), self.all.offers.lock().map(|o| o.clone()).unwrap_or_default())
    }
}
impl Phone {
    fn done(&mut self) {
        if let Some((_, 0, t)) = answered(&mut self.ask) {
            self.offer(PathBuf::from(t.trim()));
        }
    }
    fn last(&mut self) {
        if let Some(p) = self.list().iter().rev().find_map(|k| k.path.clone()) {
            self.asks.push(Ask::Open(p, false));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(url: &str, how: &str, rest: &str, body: &[u8]) -> (String, Vec<u8>) {
        let (host, word) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        let path = if rest.starts_with('!') { rest[1..].to_string() } else { format!("/{}{}", word, rest) };
        write!(s, "{} {} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n", how, path, body.len()).unwrap();
        let _ = s.write_all(body);
        let mut b = vec![];
        let _ = s.read_to_end(&mut b);
        let i = b.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8_lossy(&b[..i]).into_owned(), b[i + 4..].to_vec())
    }

    #[test]
    fn files_come_and_go() {
        let _one = crate::natives::tests_home();
        let mut p = Phone::new(None);
        p.all.stop.store(true, Ordering::Relaxed);
        p.all = Arc::new(Shared::default());
        p.begin(Some("127.0.0.1".into()));
        assert!(p.code.is_some());
        let (h, b) = ask(&p.url, "GET", "", b"");
        assert!(h.starts_with("HTTP/1.1 200") && String::from_utf8_lossy(&b).contains("Choose photos"));
        // without the word, or for anything else: nothing
        for (how, bad) in [("GET", "!/"), ("GET", "!/aaaaaaaaaa/"), ("GET", "get/0"), ("GET", "../../etc/passwd"), ("POST", "!/up?name=x"), ("DELETE", "")] {
            assert!(ask(&p.url, how, bad, b"").0.starts_with("HTTP/1.1 404"), "{} {}", how, bad);
        }
        let pic: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        for (sent, name) in [("holiday%20%C3%BC.jpg", "holiday ü.jpg"), ("holiday%20%C3%BC.jpg", "holiday ü (2).jpg"), ("..%2F..%2F.evil.jpg", "evil.jpg")] {
            assert!(ask(&p.url, "POST", &format!("up?name={}", sent), &pic).0.starts_with("HTTP/1.1 200"));
            assert_eq!(std::fs::read(home().join("Pictures").join(name)).unwrap(), pic, "{}", name);
        }
        // and one for the phone
        let f = home().join("Documents/for <you>.txt");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "hello").unwrap();
        p.offer(f);
        assert!(String::from_utf8_lossy(&ask(&p.url, "GET", "", b"").1).contains("for &lt;you&gt;.txt"));
        let (h, b) = ask(&p.url, "GET", "get/0", b"");
        assert!(h.contains("attachment") && b == b"hello");
        p.tick();
        assert!(p.told == 3 && matches!(p.asks().last(), Some(Ask::Tell(..))));
        // half of a file is not kept
        let (host, word) = p.url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        write!(s, "POST /{}up?name=half.txt HTTP/1.1\r\nContent-Length: 100\r\n\r\nabc", word).unwrap();
        drop(s);
        std::thread::sleep(Duration::from_millis(400));
        assert!(!home().join("Downloads/half.txt").exists() && !home().join("Downloads/half.txt.part").exists());
        assert!(p.list().last().unwrap().failed);
        // closed: the address is gone
        let url = p.url.clone();
        drop(p);
        std::thread::sleep(Duration::from_millis(300));
        assert!(TcpStream::connect(url.strip_prefix("http://").unwrap().split_once('/').unwrap().0).is_err());
    }

    #[test]
    fn names_are_tidied() {
        for (a, b) in [("../../x.txt", "x.txt"), ("C:\\a\\b.png", "b.png"), (".bashrc", "bashrc"), ("", "file"), ("a\nb\u{202e}gpj.exe", "abgpj.exe")] {
            assert_eq!(tidy(a), b);
        }
    }
}
