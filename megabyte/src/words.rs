//! Megabyte in German. The words are translated where they are drawn (the
//! text functions of gfx.rs), so every window, menu and message speaks the
//! chosen language without each one asking for it. The German is in
//! lang/de.txt: "English<TAB>German" a line, with "{}" for what changes
//! (a number, a name). What people wrote themselves (what they type, file
//! names, web pages, letters) is drawn "raw" and never translated.
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static GERMAN: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Inside raw(): what is drawn is not ours to translate.
    static RAW: Cell<u32> = const { Cell::new(0) };
    /// What a line with something changing in it became (it is looked for once).
    static SEEN: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
}

#[cfg(not(test))]
pub fn german() -> bool {
    GERMAN.load(Ordering::Relaxed)
}
// (the tests run side by side: each its own language)
#[cfg(test)]
thread_local! {
    static TEST_GERMAN: Cell<bool> = const { Cell::new(false) };
}
#[cfg(test)]
pub fn german() -> bool {
    TEST_GERMAN.with(|g| g.get())
}

/// The desktop's language (Settings > Language). The programs it starts get it too.
pub fn set_german(on: bool) {
    SEEN.with(|s| s.borrow_mut().clear());
    #[cfg(test)]
    {
        TEST_GERMAN.with(|g| g.set(on));
        return;
    }
    #[allow(unreachable_code)]
    GERMAN.store(on, Ordering::Relaxed);
    let (lang, language) = if on { (locale_for_german(), "de:en") } else { ("C.UTF-8".to_string(), "en") };
    std::env::set_var("LANG", &lang);
    std::env::set_var("LANGUAGE", language);
    std::env::remove_var("LC_ALL");
    std::env::remove_var("LC_MESSAGES");
}

/// A German locale that this system has (de_DE, else whatever German there is).
fn locale_for_german() -> String {
    let made = std::process::Command::new("locale").arg("-a").stderr(std::process::Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let all: Vec<&str> = made.lines().collect();
    for want in ["de_DE.utf8", "de_AT.utf8", "de_CH.utf8"] {
        if all.contains(&want) {
            return want.replace("utf8", "UTF-8");
        }
    }
    all.iter().find(|l| l.starts_with("de_") && l.ends_with("utf8")).map(|l| l.replace("utf8", "UTF-8")).unwrap_or_else(|| "de_DE.UTF-8".into())
}

/// The language this computer was set up with (/etc/default/locale), for
/// whoever has not chosen one: "de" or "en".
pub fn system_language() -> &'static str {
    static L: OnceLock<&'static str> = OnceLock::new();
    L.get_or_init(|| {
        let t = std::fs::read_to_string("/etc/default/locale").unwrap_or_default();
        let german = t.lines().any(|l| {
            let l = l.trim().trim_start_matches("export ");
            (l.starts_with("LANG=") || l.starts_with("LANGUAGE=")) && l.split_once('=').is_some_and(|(_, v)| v.trim_matches('"').starts_with("de"))
        });
        if german {
            "de"
        } else {
            "en"
        }
    })
}

/// The name of one's home folder in the places of Files.
pub fn home() -> &'static str {
    if german() {
        "Persönlicher Ordner"
    } else {
        "Home"
    }
}

/// Draws what `f` draws as it is, untranslated (what people wrote themselves).
pub fn raw<T>(f: impl FnOnce() -> T) -> T {
    RAW.with(|r| r.set(r.get() + 1));
    let out = f();
    RAW.with(|r| r.set(r.get() - 1));
    out
}

struct Book {
    exact: HashMap<&'static str, &'static str>,
    /// The English cut at each "{}", and the German.
    patterns: Vec<(Vec<&'static str>, &'static str)>,
    /// (unescaped lines: "\n" in the file)
    owned: HashMap<String, String>,
}

fn book() -> &'static Book {
    static B: OnceLock<Book> = OnceLock::new();
    B.get_or_init(|| parse(include_str!("../lang/de.txt")))
}

fn parse(text: &'static str) -> Book {
    let mut b = Book { exact: HashMap::new(), patterns: vec![], owned: HashMap::new() };
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let Some((en, de)) = line.split_once('\t') else { continue };
        if en.contains("\\n") || de.contains("\\n") {
            let (en, de) = (en.replace("\\n", "\n"), de.replace("\\n", "\n"));
            // (and each paragraph and line alone, for whoever draws them one by one)
            for cut in ["\n\n", "\n"] {
                let (e, d): (Vec<&str>, Vec<&str>) = (en.split(cut).collect(), de.split(cut).collect());
                if e.len() == d.len() && e.len() > 1 {
                    for (e, d) in e.iter().zip(&d) {
                        if !e.trim().is_empty() {
                            b.owned.entry(e.to_string()).or_insert_with(|| d.to_string());
                        }
                    }
                }
            }
            b.owned.insert(en, de);
        } else if en.contains("{}") {
            let lits: Vec<&'static str> = en.split("{}").collect();
            // (only with words of its own around what changes, or it would match anything)
            if lits.concat().chars().filter(|c| c.is_alphabetic()).count() >= 3 {
                b.patterns.push((lits, de));
            }
        } else {
            b.exact.insert(en, de);
        }
    }
    // the longest first: the most particular wins
    b.patterns.sort_by_key(|(l, _)| std::cmp::Reverse(l.iter().map(|x| x.len()).sum::<usize>()));
    b
}

/// `s` as the pattern cut at its "{}"s: what each "{}" is, for every way
/// it can be cut (a name with a space in it can be cut at more places).
fn matches_all(lits: &[&str], s: &str) -> Vec<Vec<String>> {
    let Some(rest) = s.strip_prefix(lits[0]) else { return vec![] };
    let mut out = vec![];
    fn go(lits: &[&str], rest: &str, got: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
        if lits.is_empty() {
            if rest.is_empty() {
                out.push(got.clone());
            }
            return;
        }
        let lit = lits[0];
        if lits.len() == 1 {
            if let Some(head) = rest.strip_suffix(lit) {
                got.push(head.to_string());
                out.push(got.clone());
                got.pop();
            }
            return;
        }
        for (at, _) in rest.match_indices(lit) {
            got.push(rest[..at].to_string());
            go(&lits[1..], &rest[at + lit.len()..], got, out);
            got.pop();
            if out.len() > 8 {
                return;
            }
        }
    }
    if lits.len() == 1 {
        return if rest.is_empty() { vec![vec![]] } else { vec![] };
    }
    go(&lits[1..], rest, &mut vec![], &mut out);
    out
}

#[cfg(test)]
fn matches(lits: &[&str], s: &str) -> Option<Vec<String>> {
    matches_all(lits, s).into_iter().next()
}

/// `t` with its "{}"s filled in order; a "{=}" is filled with that part in
/// German ("Give {} {}" = "Geben Sie {} {=}": the name stays, the treat is German).
fn fill(t: &str, a: &[String]) -> String {
    let mut out = String::new();
    let mut rest = t;
    let mut i = 0;
    while let Some(at) = rest.find('{') {
        let (plain, tr) = (rest[at..].starts_with("{}"), rest[at..].starts_with("{=}"));
        if !plain && !tr {
            out.push_str(&rest[..=at]);
            rest = &rest[at + 1..];
            continue;
        }
        out.push_str(&rest[..at]);
        let part = a.get(i).map(|s| s.as_str()).unwrap_or("");
        if tr {
            out.push_str(&look_up(part).unwrap_or_else(|| part.to_string()));
        } else {
            out.push_str(part);
        }
        i += 1;
        rest = &rest[at + if tr { 3 } else { 2 }..];
    }
    out.push_str(rest);
    out
}

/// In German, when the desktop speaks German and there is a German for it.
pub fn tr(s: &str) -> Cow<'_, str> {
    if !german() || s.len() < 2 || RAW.with(|r| r.get()) > 0 || !s.bytes().any(|b| b.is_ascii_alphabetic()) {
        return Cow::Borrowed(s);
    }
    look_up(s).map_or(Cow::Borrowed(s), Cow::Owned)
}

fn look_up(s: &str) -> Option<String> {
    let b = book();
    if let Some(d) = b.exact.get(s) {
        return Some(d.to_string());
    }
    if let Some(d) = b.owned.get(s) {
        return Some(d.clone());
    }
    if let Some(hit) = SEEN.with(|m| m.borrow().get(s).cloned()) {
        return hit;
    }
    let found = find(b, s);
    SEEN.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 8192 {
            m.clear();
        }
        m.insert(s.to_string(), found.clone());
    });
    found
}

fn find(b: &Book, s: &str) -> Option<String> {
    // with what changes in it
    for (lits, de) in &b.patterns {
        let all = matches_all(lits, s);
        if all.is_empty() {
            continue;
        }
        // (where a part is to be German, the way of cutting that finds it)
        let kinds: Vec<bool> = de.match_indices('{').filter(|(i, _)| de[*i..].starts_with("{}") || de[*i..].starts_with("{=}")).map(|(i, _)| de[i..].starts_with("{=}")).collect();
        let best = all.iter().find(|got| got.iter().zip(&kinds).all(|(g, t)| !t || b.exact.contains_key(g.as_str()))).unwrap_or(&all[0]);
        return Some(fill(de, best));
    }
    // the same with a mark after it ("Open…", "Name:") or spaces around it
    let t = s.trim();
    if t.len() != s.len() && t.len() >= 2 {
        let (head, tail) = (&s[..s.len() - s.trim_start().len()], &s[s.trim_end().len()..]);
        return look_up(t).map(|d| format!("{}{}{}", head, d, tail));
    }
    for mark in ["…", "...", ":", "."] {
        if let Some(stem) = s.strip_suffix(mark) {
            if let Some(d) = b.exact.get(stem) {
                return Some(format!("{}{}", d, mark));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_reads() {
        let b = book();
        assert!(b.exact.len() > 1000, "{} words", b.exact.len());
        // every "{}" has its place in the German
        for (en, de) in include_str!("../lang/de.txt").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')) {
            assert_eq!(en.matches("{}").count(), de.matches("{}").count() + de.matches("{=}").count(), "{}", en);
            assert!(!de.trim().is_empty(), "{}", en);
        }
        // a German that is itself an English line would be translated twice
        let mut twice = vec![];
        for (en, de) in &b.exact {
            if let Some(other) = b.exact.get(de) {
                if other != de && en != de {
                    twice.push(format!("{} -> {} -> {}", en, de, other));
                }
            }
        }
        assert!(twice.is_empty(), "{:#?}", twice);
    }

    #[test]
    fn german_where_it_is_drawn() {
        set_german(true);
        assert_eq!(tr("Settings"), "Einstellungen");
        assert_eq!(tr("Settings…"), "Einstellungen…");
        assert_eq!(tr("  Settings"), "  Einstellungen");
        assert_eq!(tr("12 GB free"), "12 GB frei");
        assert_eq!(tr("no such words here at all"), "no such words here at all");
        assert_eq!(raw(|| tr("Settings").into_owned()), "Settings", "(what people wrote)");
        assert_eq!(tr("Give Sir Quack some peas"), "Geben Sie Sir Quack ein paar Erbsen", "(the name stays, the treat is German)");
        assert_eq!(tr("Give Mochi a little fish"), "Geben Sie Mochi einen kleinen Fisch");
        set_german(false);
        assert_eq!(tr("Settings"), "Settings");
    }

    #[test]
    fn patterns_cut_right() {
        assert_eq!(matches(&["Copying ", " of ", " MB"], "Copying 3 of 9 MB"), Some(vec!["3".to_string(), "9".to_string()]));
        assert_eq!(matches(&["", " free"], "12 GB free"), Some(vec!["12 GB".to_string()]));
        assert_eq!(matches(&["", " free"], "12 GB frei"), None);
        assert_eq!(fill("{} frei", &["12 GB".to_string()]), "12 GB frei");
        assert_eq!(matches_all(&["Give ", " ", ""], "Give Sir Quack some peas").len(), 3, "(each space a place to cut)");
    }
}
