//! The other side: a program in a window asks the desktop for a form or for one
//! of the desktop's own programs, and waits for the answer.
use crate::json::quote;
use std::io::{BufRead, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::Command;

/// The answer: a number, and text. None: there is no desktop that can.
fn ask(what: &str, more: &str) -> Option<(i32, String)> {
    let mut s = UnixStream::connect(std::env::var_os("KB_DESK_SOCK")?).ok()?;
    let win = std::env::var("KB_WIN").ok()?;
    let cwd = std::env::current_dir().map_or(String::new(), |d| d.display().to_string());
    writeln!(s, r#"{{"run": "{}", "win": {}, "pid": {}, "cwd": {}{}}}"#, what, quote(&win), std::process::id(), quote(&cwd), more).ok()?;
    let mut t = String::new();
    s.read_to_string(&mut t).ok()?;
    let (code, rest) = t.split_once('\n').unwrap_or((&t, ""));
    // (closed without a word: the window is gone)
    let code = code.trim().parse().unwrap_or(255);
    (code != 125).then(|| (code, rest.to_string()))
}

pub fn dialog(args: &[String]) -> i32 {
    let list = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(", ");
    let Some((code, text)) = ask("dialog", &format!(r#", "args": [{}]"#, list)) else {
        // What forms cannot do (yet), the real one does.
        eprintln!("megabyte: {}", Command::new("dialog").args(args).exec());
        return 255;
    };
    if args.iter().any(|a| a == "--gauge") {
        gauge();
    }
    // (like dialog: what was chosen goes to standard error)
    let _ = std::io::stderr().write_all(text.as_bytes());
    code
}

/// A gauge reads numbers, and texts between two lines XXX.
fn gauge() {
    let mut box_ = None;
    for l in std::io::stdin().lock().lines().map_while(Result::ok) {
        match (&mut box_, l.trim()) {
            (None, "XXX") => box_ = Some(vec![]),
            (Some(v), "XXX") => {
                let v: Vec<String> = std::mem::take(v);
                box_ = None;
                let p = v.first().and_then(|p| p.trim().parse::<f32>().ok()).unwrap_or(0.0);
                ask("feed", &format!(r#", "percent": {}, "text": {}"#, p as i32, quote(&v.get(1..).unwrap_or(&[]).join("\n"))));
            }
            (Some(v), _) => v.push(l),
            (None, n) => {
                if let Ok(p) = n.parse::<f32>() {
                    ask("feed", &format!(r#", "percent": {}"#, p as i32));
                }
            }
        }
    }
}

/// 125: there is none for this, or not here.
pub fn native(id: &str, file: Option<&str>) -> i32 {
    ask("native", &format!(r#", "id": {}, "path": {}"#, quote(id), quote(file.unwrap_or("")))).map_or(125, |a| a.0)
}

pub fn start(id: &str) -> i32 {
    ask("start", &format!(r#", "id": {}"#, quote(id))).map_or(125, |a| a.0)
}

/// Change a setting of the desktop.
pub fn set(key: &str, value: &str) -> i32 {
    ask("set", &format!(r#", "key": {}, "value": {}"#, quote(key), quote(value))).map_or(125, |a| a.0)
}
