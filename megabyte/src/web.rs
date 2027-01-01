//! The web browser: pages as text, links, pictures and forms (no scripts and
//! no styles). curl fetches them; pages that need more open in ELinks.
use crate::apps::{answered, asking, draw_tools, tool_at, Asking};
use crate::edit::Field;
use crate::gfx::{fit, mix, text_width, Canvas, Rect};
use crate::keys::{Key, Sym, ALT, CTRL};
use crate::look::{home, Look};
use crate::natives::{button, decode, Ask, Mouse, Native, Picture};
use crate::sys;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};

const START: &str = "file:///usr/share/kilobyte/megabyte.html";
const SEARCH: &str = "https://lite.duckduckgo.com/lite/?q=";

// --- addresses --------------------------------------------------------------------------
pub fn encode(t: &str) -> String {
    t.bytes().map(|b| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        b' ' => "+".into(),
        b => format!("%{:02X}", b),
    }).collect()
}
fn decode_percent(t: &str) -> String {
    let b = t.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        match (b[i], t.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A link's address, seen from the page it is on.
pub fn join(base: &str, to: &str) -> String {
    let to = to.trim();
    let scheme = to.split_once(':').is_some_and(|(s, _)| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && s.starts_with(|c: char| c.is_ascii_alphabetic()));
    if scheme {
        return to.into();
    }
    let base = base.split('#').next().unwrap_or("");
    if to.is_empty() || to.starts_with('#') {
        return format!("{}{}", base, to);
    }
    let (proto, rest) = base.split_once("://").unwrap_or(("https", base));
    if let Some(t) = to.strip_prefix("//") {
        return format!("{}://{}", proto, t);
    }
    let cut = rest.find('/').unwrap_or(rest.len());
    let (host, path) = rest.split_at(cut);
    let path = path.split('?').next().unwrap_or("");
    if to.starts_with('?') {
        return format!("{}://{}{}{}", proto, host, path, to);
    }
    let (way, query) = to.find(['?', '#']).map_or((to, ""), |i| to.split_at(i));
    let whole = if way.starts_with('/') { way.to_string() } else { format!("{}/{}", path.rsplit_once('/').map_or("", |p| p.0), way) };
    let mut parts: Vec<&str> = vec![];
    for p in whole.split('/').skip(1) {
        match p {
            "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    if whole.ends_with("/.") || whole.ends_with("/..") {
        parts.push("");
    }
    format!("{}://{}/{}{}", proto, host, parts.join("/"), query)
}

/// What was typed into the address field: an address, or words to look for.
fn meant(t: &str) -> String {
    let t = t.trim();
    if t.starts_with('/') {
        return format!("file://{}", t);
    }
    if t.contains("://") || t.starts_with("about:") {
        return t.into();
    }
    let host = t.split(['/', '?', ':']).next().unwrap_or("");
    let looks = !t.contains(' ') && (host == "localhost" || host.contains('.') && host.split('.').all(|p| !p.is_empty()) && host.split('.').next_back().is_some_and(|p| p.len() > 1));
    if looks { format!("https://{}", t) } else { format!("{}{}", SEARCH, encode(t)) }
}

// --- reading HTML ----------------------------------------------------------------------------
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Style {
    bold: bool,
    mono: bool,
    /// 0 is ordinary text, 1 and 2 are large.
    head: u8,
    link: Option<u32>,
    dim: bool,
    /// Its own colour, as the page asks for it (0xrrggbb).
    ink: Option<u32>,
}
#[derive(Clone, Debug, PartialEq)]
enum Bit {
    Text(String, Style),
    /// A new line; so many pixels of room before it, how far in it is.
    Line(i32, i32),
    /// In front of the line: a dot or a number.
    Dot(String),
    Rule,
    Picture { src: String, alt: String, size: (i32, i32), link: Option<u32> },
    Input(usize),
    Anchor(String),
}
#[derive(Clone, Debug, PartialEq)]
enum What {
    Text { hidden: bool },
    Check { on: bool, one: bool },
    Choice { list: Vec<(String, String)>, sel: usize },
    Submit,
    Hidden,
}
#[derive(Clone, Debug)]
struct Input {
    form: usize,
    name: String,
    value: String,
    what: What,
    wide: i32,
}
#[derive(Clone, Debug, Default)]
struct Form {
    action: String,
    post: bool,
}
#[derive(Default)]
struct Page {
    url: String,
    title: String,
    bits: Vec<Bit>,
    links: Vec<String>,
    inputs: Vec<Input>,
    forms: Vec<Form>,
}

fn entity(t: &str) -> Option<String> {
    let n = match t.strip_prefix('#') {
        Some(n) => {
            let v = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
            return char::from_u32(v).map(|c| c.to_string());
        }
        None => t,
    };
    const NAMES: &str = "amp & lt < gt > quot \" apos ' copy © reg ® trade ™ mdash — ndash – hellip … lsquo ‘ rsquo ’ ldquo “ rdquo ” sbquo ‚ bdquo „ laquo « raquo » lsaquo ‹ rsaquo › bull • middot · times × divide ÷ deg ° plusmn ± frac12 ½ frac14 ¼ frac34 ¾ sup2 ² sup3 ³ euro € pound £ yen ¥ cent ¢ sect § para ¶ larr ← uarr ↑ rarr → darr ↓ harr ↔ check ✓ star ☆ hearts ♥ iexcl ¡ iquest ¿ szlig ß auml ä ouml ö uuml ü Auml Ä Ouml Ö Uuml Ü eacute é egrave è ecirc ê euml ë aacute á agrave à acirc â atilde ã aring å aelig æ ccedil ç iacute í igrave ì icirc î iuml ï ntilde ñ oacute ó ograve ò ocirc ô otilde õ oslash ø uacute ú ugrave ù ucirc û yacute ý Eacute É Egrave È Agrave À Aacute Á Aring Å Ccedil Ç Ntilde Ñ Oslash Ø AElig Æ micro µ ordf ª ordm º pi π infin ∞ ne ≠ le ≤ ge ≥ asymp ≈ minus −";
    if matches!(n, "nbsp" | "ensp" | "emsp" | "thinsp") {
        return Some("\u{a0}".into());
    }
    if matches!(n, "shy" | "zwnj" | "zwj" | "lrm" | "rlm") {
        return Some(String::new());
    }
    let v: Vec<&str> = NAMES.split(' ').collect();
    v.chunks_exact(2).find(|p| p[0] == n).map(|p| p[1].to_string())
}
fn unescape(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.char_indices().skip(1).find(|(_, c)| !c.is_ascii_alphanumeric() && *c != '#').map_or(rest.len(), |x| x.0);
        match entity(&rest[1..end]) {
            Some(s) if end <= 12 => {
                out += &s;
                rest = &rest[end + rest[end..].starts_with(';') as usize..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

struct Tag {
    name: String,
    close: bool,
    args: HashMap<String, String>,
}
/// `t` begins after the `<`; gives the tag and what follows it.
fn tag(t: &str) -> Option<(Tag, &str)> {
    let close = t.starts_with('/');
    let s = if close { &t[1..] } else { t };
    if !s.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let n = s.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(s.len());
    let name = s[..n].to_ascii_lowercase();
    let mut args = HashMap::new();
    let mut s = &s[n..];
    loop {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if s.is_empty() {
            return Some((Tag { name, close, args }, ""));
        }
        if let Some(rest) = s.strip_prefix('>') {
            return Some((Tag { name, close, args }, rest));
        }
        let n = s.char_indices().skip(1).find(|(_, c)| c.is_whitespace() || "=>/".contains(*c)).map_or(s.len(), |x| x.0);
        let key = s[..n].to_ascii_lowercase();
        s = s[n..].trim_start();
        let mut v = "";
        if let Some(rest) = s.strip_prefix('=') {
            s = rest.trim_start();
            let q = s.chars().next().filter(|c| *c == '"' || *c == '\'');
            if let Some(q) = q {
                let end = s[1..].find(q).map_or(s.len() - 1, |e| e);
                v = &s[1..1 + end];
                s = s.get(end + 2..).unwrap_or("");
            } else {
                let end = s.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(s.len());
                v = &s[..end];
                s = &s[end..];
            }
        }
        args.entry(key).or_insert_with(|| unescape(v));
    }
}

struct Reader {
    p: Page,
    base: String,
    /// Every open thing that changes the style, by its tag.
    styles: Vec<(String, Style)>,
    lists: Vec<Option<i32>>,
    quote: i32,
    form: usize,
    pre: u32,
    text: String,
    /// Nothing on this line yet; how much room was asked for before it.
    fresh: bool,
    room: i32,
    begun: bool,
    in_title: bool,
    select: Option<usize>,
    option: Option<String>,
    cell: bool,
}

impl Reader {
    fn style(&self) -> Style {
        self.styles.last().map_or(Style::default(), |s| s.1)
    }
    fn indent(&self) -> i32 {
        self.lists.len() as i32 * 22 + self.quote * 24
    }
    fn flush(&mut self) {
        if self.text.is_empty() {
            return;
        }
        let t = std::mem::take(&mut self.text);
        if self.pre == 0 && self.fresh && t.trim_matches(' ').is_empty() {
            return;
        }
        self.begin();
        let t = if self.pre == 0 && self.fresh { t.trim_start_matches(' ').to_string() } else { t };
        self.fresh = false;
        self.p.bits.push(Bit::Text(t, self.style()));
    }
    /// The line really begins: now its room counts.
    fn begin(&mut self) {
        if !self.begun {
            self.p.bits.push(Bit::Line(self.room, self.indent()));
            (self.begun, self.room) = (true, 0);
        }
    }
    fn line(&mut self, room: i32) {
        self.flush();
        self.room = self.room.max(room);
        (self.fresh, self.begun, self.cell) = (true, false, false);
    }
    fn words(&mut self, t: &str) {
        let t = unescape(t);
        if self.in_title {
            self.p.title += &t;
            return;
        }
        if let Some(o) = &mut self.option {
            *o += &t;
            return;
        }
        if self.select.is_some() {
            return;
        }
        if self.pre > 0 {
            for (i, l) in t.split('\n').enumerate() {
                if i > 0 {
                    self.begin();
                    self.line(0);
                    self.begin();
                }
                self.text += &l.replace('\t', "    ").replace('\r', "");
                self.flush();
            }
            return;
        }
        for ch in t.chars() {
            let space = ch.is_whitespace() && ch != '\u{a0}';
            if space && (self.text.ends_with(' ') || self.text.is_empty() && (self.fresh || self.ends_with_space())) {
                continue;
            }
            self.text.push(if space { ' ' } else { ch });
        }
    }
    fn ends_with_space(&self) -> bool {
        matches!(self.p.bits.last(), Some(Bit::Text(t, _)) if t.ends_with(' '))
    }
    fn put(&mut self, b: Bit) {
        self.flush();
        self.begin();
        self.fresh = false;
        self.p.bits.push(b);
    }
    fn styled(&mut self, name: &str, f: impl FnOnce(&mut Style)) {
        self.flush();
        let mut s = self.style();
        f(&mut s);
        self.styles.push((name.into(), s));
    }
    fn end_option(&mut self) {
        if let (Some(t), Some(i)) = (self.option.take(), self.select) {
            if let What::Choice { list, .. } = &mut self.p.inputs[i].what {
                if let Some(l) = list.last_mut() {
                    l.1 = t.split_whitespace().collect::<Vec<_>>().join(" ");
                    if l.0 == "\0" {
                        l.0 = l.1.clone();
                    }
                }
            }
        }
    }
    fn tag(&mut self, t: Tag) {
        // a colour or weight of its own, for what is inside it
        let css = t.args.get("style").map_or(String::new(), |s| s.to_lowercase());
        let ink = css_value(&css, "color").or_else(|| t.args.get("color").filter(|_| t.name == "font").cloned()).and_then(|c| colour(&c));
        let heavy = css_value(&css, "font-weight").is_some_and(|w| w == "bold" || w == "bolder" || w.parse::<i32>().is_ok_and(|n| n >= 600));
        let void = ["br", "img", "input", "hr", "meta", "link", "source", "wbr", "area", "col", "base"].contains(&t.name.as_str());
        let (name, close) = (t.name.clone(), t.close);
        // (kept apart from the tag's own style, and ended before it)
        let own = format!("{}+", name);
        if close {
            if let Some(i) = self.styles.iter().rposition(|s| s.0 == own) {
                self.flush();
                self.styles.truncate(i);
            }
        }
        self.tag_itself(t);
        if !close && !void && (ink.is_some() || heavy) {
            self.styled(&own, |s| {
                s.ink = ink.or(s.ink);
                s.bold |= heavy;
            });
        }
    }
    fn tag_itself(&mut self, t: Tag) {
        let get = |k: &str| t.args.get(k).cloned().unwrap_or_default();
        let n = t.name.as_str();
        if t.close {
            match n {
                "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre" | "table" | "form" | "figure" | "dl" => self.line(if n == "form" { 6 } else { 12 }),
                "ul" | "ol" => {
                    self.flush();
                    self.lists.pop();
                    self.line(if self.lists.is_empty() { 10 } else { 0 });
                }
                "div" | "section" | "article" | "header" | "footer" | "nav" | "main" | "aside" | "li" | "tr" | "dt" | "dd" | "fieldset" | "address" | "center" | "details" | "summary" | "figcaption" | "caption" => self.line(0),
                "title" => self.in_title = false,
                "option" => self.end_option(),
                "select" => {
                    self.end_option();
                    self.select = None;
                }
                "button" => self.select = None,
                _ => {}
            }
            if n == "blockquote" {
                self.quote = (self.quote - 1).max(0);
            }
            if n == "pre" {
                self.pre = self.pre.saturating_sub(1);
            }
            if let Some(i) = self.styles.iter().rposition(|s| s.0 == n) {
                self.flush();
                self.styles.truncate(i);
            }
            return;
        }
        if let Some(id) = t.args.get("id").or(t.args.get("name").filter(|_| n == "a")) {
            self.flush();
            self.p.bits.push(Bit::Anchor(id.clone()));
        }
        if matches!(n, "main" | "article" | "h1") {
            self.flush();
            self.p.bits.push(Bit::Anchor(if n == "h1" { HEADING } else { CONTENT }.into()));
        }
        match n {
            "title" => self.in_title = self.p.title.is_empty(),
            "base" if !get("href").is_empty() => self.base = join(&self.base, &get("href")),
            "br" => {
                self.begin_after_flush();
                self.line(0);
            }
            "p" | "table" | "figure" | "dl" => self.line(12),
            "div" | "section" | "article" | "header" | "footer" | "nav" | "main" | "aside" | "tr" | "dt" | "fieldset" | "address" | "center" | "details" | "summary" | "figcaption" | "caption" => self.line(0),
            "dd" => self.line(0),
            "h1" | "h2" => {
                self.line(18);
                self.styled(n, |s| (s.head, s.bold) = (if n == "h1" { 2 } else { 1 }, true));
            }
            "h3" | "h4" | "h5" | "h6" => {
                self.line(14);
                self.styled(n, |s| s.bold = true);
            }
            "b" | "strong" | "th" | "em" | "i" | "mark" => {
                if n == "th" && std::mem::replace(&mut self.cell, true) {
                    self.words("\u{a0} \u{a0}");
                }
                self.styled(n, |s| s.bold = true);
            }
            "td" => {
                if std::mem::replace(&mut self.cell, true) {
                    self.words("\u{a0} \u{a0}");
                }
            }
            "small" | "s" | "del" => self.styled(n, |s| s.dim = true),
            "code" | "kbd" | "tt" | "samp" => self.styled(n, |s| s.mono = true),
            "pre" => {
                self.line(12);
                self.pre += 1;
                self.styled(n, |s| s.mono = true);
            }
            "blockquote" => {
                self.line(12);
                self.quote += 1;
            }
            "ul" | "ol" => {
                self.line(if self.lists.is_empty() { 8 } else { 0 });
                self.lists.push((n == "ol").then(|| get("start").parse().unwrap_or(1)));
            }
            "li" => {
                self.line(2);
                let dot = match self.lists.last_mut() {
                    Some(Some(i)) => {
                        *i += 1;
                        format!("{}.", *i - 1)
                    }
                    _ => "•".into(),
                };
                self.begin();
                self.p.bits.push(Bit::Dot(dot));
            }
            "hr" => {
                self.line(8);
                self.put(Bit::Rule);
                self.line(8);
            }
            "a" if t.args.contains_key("href") => {
                self.p.links.push(join(&self.base, &get("href")));
                let i = self.p.links.len() as u32 - 1;
                self.styled("a", |s| s.link = Some(i));
            }
            "img" => {
                // (srcset or data-src: pages that load them with scripts)
                let src = [get("src"), get("data-src")].into_iter().find(|s| !s.is_empty() && !s.starts_with("data:")).unwrap_or_default();
                let size = (get("width").parse().unwrap_or(0), get("height").parse().unwrap_or(0));
                // a dot that counts visitors is no picture
                if !src.is_empty() && !matches!(size, (1..=3, _) | (_, 1..=3)) {
                    let link = self.style().link;
                    let src = join(&self.base, &src);
                    self.put(Bit::Picture { src, alt: get("alt"), size, link });
                }
            }
            "form" => {
                self.line(6);
                self.p.forms.push(Form { action: join(&self.base, &get("action")), post: get("method").eq_ignore_ascii_case("post") });
                self.form = self.p.forms.len() - 1;
            }
            "input" | "textarea" | "button" | "select" => {
                if self.p.forms.is_empty() {
                    self.p.forms.push(Form { action: self.base.clone(), post: false });
                }
                let kind = get("type").to_ascii_lowercase();
                let what = match (n, kind.as_str()) {
                    ("select", _) => What::Choice { list: vec![], sel: 0 },
                    ("button", "button" | "reset") | ("input", "reset" | "button" | "file") => return,
                    ("button", _) | ("input", "submit" | "image") => What::Submit,
                    ("input", "hidden") => What::Hidden,
                    ("input", "checkbox" | "radio") => What::Check { on: t.args.contains_key("checked"), one: kind == "radio" },
                    _ => What::Text { hidden: kind == "password" },
                };
                let mut value = get("value");
                if what == What::Submit && value.is_empty() {
                    value = [get("aria-label"), get("title")].into_iter().find(|t| !t.is_empty()).unwrap_or("OK".into());
                } else if matches!(what, What::Check { .. }) && value.is_empty() {
                    value = "on".into();
                }
                let wide = match &what {
                    What::Text { .. } => (get("size").parse::<i32>().unwrap_or(24) * 8 + 24).clamp(70, 420),
                    What::Submit => text_width(&value) + 28,
                    What::Check { .. } => 18,
                    _ => 160,
                };
                self.p.inputs.push(Input { form: self.form.min(self.p.forms.len() - 1), name: get("name"), value, wide, what: what.clone() });
                let i = self.p.inputs.len() - 1;
                if what != What::Hidden {
                    self.put(Bit::Input(i));
                }
                if n == "select" || n == "button" {
                    self.select = Some(i);
                }
            }
            "option" => {
                self.end_option();
                if let Some(i) = self.select {
                    if let What::Choice { list, sel } = &mut self.p.inputs[i].what {
                        if t.args.contains_key("selected") {
                            *sel = list.len();
                        }
                        list.push((t.args.get("value").cloned().unwrap_or("\0".into()), String::new()));
                        self.option = Some(String::new());
                    }
                }
            }
            "video" | "audio" | "iframe" => {
                let src = get("src");
                if !src.is_empty() {
                    self.p.links.push(join(&self.base, &src));
                    let i = self.p.links.len() as u32 - 1;
                    self.put(Bit::Text(format!("[{}]", n), Style { link: Some(i), ..Default::default() }));
                }
            }
            _ => {}
        }
    }
    fn begin_after_flush(&mut self) {
        self.flush();
        self.begin();
    }
}

/// One property of a style attribute: `color` in "font-size:2em; color:#c00".
fn css_value(css: &str, key: &str) -> Option<String> {
    css.split(';').filter_map(|d| d.split_once(':')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().trim_end_matches("!important").trim().to_string()).filter(|v| !v.is_empty())
}
/// #rgb, #rrggbb, rgb(r, g, b) or a few names, as 0xrrggbb.
fn colour(c: &str) -> Option<u32> {
    let c = c.trim().to_lowercase();
    if let Some(h) = c.strip_prefix('#') {
        let h: String = if h.len() == 3 { h.chars().flat_map(|x| [x, x]).collect() } else { h.chars().take(6).collect() };
        return (h.len() == 6).then(|| u32::from_str_radix(&h, 16).ok()).flatten();
    }
    if let Some(v) = c.strip_prefix("rgb(").or(c.strip_prefix("rgba(")) {
        let n: Vec<u32> = v.trim_end_matches(')').split(',').take(3).filter_map(|x| x.trim().trim_end_matches('%').parse::<f32>().ok()).map(|x| x.clamp(0.0, 255.0) as u32).collect();
        return (n.len() == 3).then(|| n[0] << 16 | n[1] << 8 | n[2]);
    }
    Some(match c.as_str() {
        "black" => 0x000000, "white" => 0xffffff, "red" => 0xff0000, "green" => 0x008000, "blue" => 0x0000ff,
        "gray" | "grey" => 0x808080, "silver" => 0xc0c0c0, "maroon" => 0x800000, "navy" => 0x000080, "purple" => 0x800080,
        "teal" => 0x008080, "olive" => 0x808000, "orange" => 0xffa500, "darkred" => 0x8b0000, "darkblue" => 0x00008b,
        "darkgreen" => 0x006400, "darkgray" | "darkgrey" => 0xa9a9a9, "brown" => 0xa52a2a, "crimson" => 0xdc143c,
        _ => return None,
    })
}

fn read_html(t: &str, url: &str) -> Page {
    let mut r = Reader {
        p: Page { url: url.into(), ..Default::default() },
        base: url.into(),
        styles: vec![],
        lists: vec![],
        quote: 0,
        form: 0,
        pre: 0,
        text: String::new(),
        fresh: true,
        room: 0,
        begun: false,
        in_title: false,
        select: None,
        option: None,
        cell: false,
    };
    let mut rest = t;
    // what is not shown: the tag, and how deep in others of its name
    let mut hidden: Option<(String, u32)> = None;
    while !rest.is_empty() {
        let i = rest.find('<').unwrap_or(rest.len());
        if hidden.is_none() && i > 0 {
            r.words(&rest[..i]);
        }
        rest = &rest[i..];
        if rest.is_empty() {
            break;
        }
        if let Some(c) = rest.strip_prefix("<!--") {
            rest = c.find("-->").map_or("", |e| &c[e + 3..]);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
            continue;
        }
        let Some((t, after)) = tag(&rest[1..]) else {
            if hidden.is_none() {
                r.words("<");
            }
            rest = &rest[1..];
            continue;
        };
        rest = after;
        if let Some((name, deep)) = &mut hidden {
            if t.name == *name {
                *deep = if t.close { *deep - 1 } else { *deep + 1 };
                if *deep == 0 {
                    hidden = None;
                }
            }
            continue;
        }
        if !t.close {
            // (their inside is no HTML)
            if matches!(t.name.as_str(), "script" | "style") {
                let end = format!("</{}", t.name);
                let low = rest.as_bytes().windows(end.len()).position(|w| w.eq_ignore_ascii_case(end.as_bytes()));
                rest = low.map_or("", |e| rest[e..].find('>').map_or("", |g| &rest[e + g + 1..]));
                continue;
            }
            let void = ["br", "img", "input", "hr", "meta", "link", "source", "wbr", "area", "col"].contains(&t.name.as_str());
            let style = t.args.get("style").map_or(String::new(), |s| s.replace(' ', "").to_lowercase());
            let gone = matches!(t.name.as_str(), "svg" | "template" | "object" | "canvas" | "datalist") || t.args.contains_key("hidden") || style.contains("display:none") || t.args.get("aria-hidden").is_some_and(|v| v == "true" && t.name != "a" && t.name != "img");
            if gone && !void {
                hidden = Some((t.name, 1));
                continue;
            }
            if gone {
                continue;
            }
        }
        r.tag(t);
    }
    r.flush();
    r.p.title = r.p.title.split_whitespace().collect::<Vec<_>>().join(" ");
    r.p
}

fn read_text(t: &str, url: &str) -> Page {
    let mono = Style { mono: true, ..Default::default() };
    let bits = t.lines().flat_map(|l| [Bit::Line(0, 0), Bit::Text(l.replace('\t', "    "), mono)]).collect();
    Page { url: url.into(), bits, ..Default::default() }
}

// --- a letter written in HTML ------------------------------------------------------------------
/// An email in HTML, shown as the Browser shows a page: headings, lists,
/// quotes, bold text, colours and links. Nothing is fetched from the Internet,
/// not even pictures: they would tell the sender that it was read (and when).
/// Links are only followed when somebody clicks them.
pub struct Rich {
    page: Page,
    laid: Laid,
    pics: HashMap<String, Option<crate::natives::Picture>>,
    wide: i32,
    pub top: i32,
    shown: i32,
    /// The address of the link under the pointer.
    pub over: String,
}
const RICH_PAD: (i32, i32) = (10, 8);
impl Rich {
    pub fn new(html: &str) -> Rich {
        let page = read_html(html, "");
        // (no picture comes: those without words are left out)
        let pics = page.bits.iter().filter_map(|b| if let Bit::Picture { src, .. } = b { Some((src.clone(), None)) } else { None }).collect();
        Rich { page, laid: Laid::default(), pics, wide: 0, top: 0, shown: 1, over: String::new() }
    }
    /// Is there anything to show? (Some letters are only a picture.)
    pub fn empty(&self) -> bool {
        !self.page.bits.iter().any(|b| matches!(b, Bit::Text(t, _) if !t.trim().is_empty()))
    }
    fn fit(&mut self, v: Rect) {
        let w = (v.w - 2 * RICH_PAD.0 - 10).max(80);
        if w != self.wide {
            self.laid = lay(&self.page, w, &self.pics);
            self.wide = w;
        }
        self.shown = v.h;
        self.top = self.top.clamp(0, (self.laid.high + 2 * RICH_PAD.1 - v.h).max(0));
    }
    pub fn scroll(&mut self, n: i32) {
        self.top = (self.top + n).max(0);
    }
    /// The link at this place of the view (from its corner).
    pub fn link_at(&self, x: i32, y: i32) -> Option<String> {
        let (x, y) = (x - RICH_PAD.0, y - RICH_PAD.1 + self.top);
        self.laid.v.iter().find(|p| p.r.contains(x, y)).and_then(|p| match &p.s {
            Shape::Word(_, Style { link: Some(i), .. }) | Shape::Picture(_, _, Some(i)) => self.page.links.get(*i as usize).cloned(),
            _ => None,
        })
    }
    /// The pointer is here: true if another link is under it now.
    pub fn hover(&mut self, x: i32, y: i32) -> bool {
        let to = self.link_at(x, y).unwrap_or_default();
        std::mem::replace(&mut self.over, to.clone()) != to
    }
    pub fn draw(&mut self, c: &mut Canvas, v: Rect, l: &Look) {
        self.fit(v);
        let old = c.push_clip(v);
        let (px, py) = (v.x + RICH_PAD.0, v.y + RICH_PAD.1 - self.top);
        let link = if crate::gfx::luma(l.well) > 128 { mix(l.accent, 0, 50) } else { mix(l.accent, 0xffffff, 40) };
        let plain = mix(l.text, l.well, 35);
        // (a colour that would hardly be seen on this ground is not used)
        let seen = |k: u32| (crate::gfx::luma(k) as i32 - crate::gfx::luma(l.well) as i32).abs() >= 90;
        for p in &self.laid.v {
            let q = p.r.shift(px, py);
            if q.bottom() < v.y || q.y > v.bottom() {
                continue;
            }
            match &p.s {
                Shape::Word(t, s) => {
                    let usual = if s.link.is_some() { link } else if s.dim { l.dim } else if s.bold || s.head > 0 { l.text } else { plain };
                    let ink = s.ink.filter(|k| s.link.is_none() && seen(*k)).unwrap_or(usual);
                    if s.mono {
                        t.chars().enumerate().filter(|(_, ch)| *ch != ' ').for_each(|(i, ch)| c.cell(q.x + i as i32 * 8, q.y + 1, ch, ink, None, false));
                    } else {
                        crate::words::raw(|| c.text_big(q.x, q.y + 1, t, ink, if s.head > 0 { 2 } else { 1 }));
                    }
                    if s.link.is_some() {
                        let w = size_of(t.trim_end_matches(' '), *s).0;
                        let on = s.link.and_then(|i| self.page.links.get(i as usize)) == Some(&self.over);
                        if on { c.fill(Rect::new(q.x, q.bottom() - 1, w, 1), link) } else { c.dither(Rect::new(q.x, q.bottom() - 1, w, 1), link, 10) }
                    }
                }
                Shape::Rule => c.fill(Rect::new(q.x, q.y + 4, q.w, 1), mix(l.well, l.dim, 130)),
                Shape::Picture(_, alt, at) => {
                    c.frame(q, 1, mix(l.well, l.dim, 110));
                    crate::words::raw(|| c.text_fit(q.x + 8, q.y + 5, q.w - 14, alt, if at.is_some() { link } else { l.dim }));
                }
                Shape::Input(_) => {}
            }
        }
        c.set_clip(old);
        crate::natives::scroll_mark(c, Rect::new(v.right() - 8, v.y + 1, 8, v.h - 2), self.top, self.shown, self.laid.high + 2 * RICH_PAD.1, l);
    }
}

// --- laying it out ----------------------------------------------------------------------------
enum Shape {
    Word(String, Style),
    Picture(String, String, Option<u32>),
    Input(usize),
    Rule,
}
struct Put {
    r: Rect,
    s: Shape,
}
#[derive(Default)]
struct Laid {
    v: Vec<Put>,
    high: i32,
    anchors: HashMap<String, i32>,
}

fn size_of(t: &str, s: Style) -> (i32, i32) {
    if s.mono {
        (t.chars().count() as i32 * 8, 18)
    } else if s.head > 0 {
        (text_width(t) * 2, 36)
    } else {
        (text_width(t), 19)
    }
}
fn picture_size(have: Option<(i32, i32)>, want: (i32, i32), alt: &str, w: i32) -> (i32, i32) {
    let (a, b) = match (have, want) {
        (None, _) if want.0 > 0 && want.1 > 0 => want,
        (None, _) => return ((text_width(alt) + 20).clamp(40, w.max(40)), 26),
        (Some((pw, ph)), (a, _)) if a > 0 => (a, ph * a / pw.max(1)),
        (Some((pw, ph)), (_, b)) if b > 0 => (pw * b / ph.max(1), b),
        (Some(p), _) => p,
    };
    if a > w { (w, (b as i64 * w as i64 / a as i64) as i32) } else { (a, b) }
}

fn lay(p: &Page, w: i32, pics: &HashMap<String, Option<Picture>>) -> Laid {
    let mut out = Laid::default();
    let (mut x, mut y, mut left, mut from, mut high) = (0, 0, 0, 0usize, 19);
    // (the words of a line stand on one ground)
    fn end(out: &mut Laid, from: &mut usize, y: &mut i32, high: &mut i32) {
        for q in &mut out.v[*from..] {
            q.r.y = *y + *high - q.r.h;
        }
        *y += *high;
        *from = out.v.len();
        *high = 19;
    }
    let mut first = true;
    for b in &p.bits {
        match b {
            Bit::Line(room, indent) => {
                if !first {
                    end(&mut out, &mut from, &mut y, &mut high);
                }
                y += if first { 0 } else { *room };
                left = (*indent).min(w / 2);
                x = left;
                first = false;
            }
            Bit::Dot(t) => {
                let tw = text_width(t);
                out.v.push(Put { r: Rect::new((left - 6 - tw).max(0), 0, tw, 19), s: Shape::Word(t.clone(), Style { dim: true, ..Default::default() }) });
            }
            Bit::Anchor(a) => {
                out.anchors.entry(a.clone()).or_insert(y);
            }
            Bit::Text(t, s) => {
                let mut run = String::new();
                let mut wide = 0;
                for word in t.split_inclusive(' ') {
                    let gap = if s.head > 0 { 2 } else if s.mono { 0 } else { 1 };
                    let ww = size_of(word.trim_end_matches(' '), *s).0;
                    if x + wide + ww > w && (x > left || !run.is_empty()) {
                        if !run.is_empty() {
                            high = high.max(size_of("x", *s).1);
                            out.v.push(Put { r: Rect::new(x, 0, wide, size_of("x", *s).1), s: Shape::Word(std::mem::take(&mut run), *s) });
                        }
                        end(&mut out, &mut from, &mut y, &mut high);
                        x = left;
                    }
                    // a word longer than the page (an address) is cut
                    let mut word = word;
                    while size_of(word, *s).0 > w - left && word.chars().count() > 4 {
                        let n = word.char_indices().map(|c| c.0).take_while(|i| size_of(&word[..*i], *s).0 <= w - left).last().filter(|n| *n > 0);
                        let Some(n) = n else { break };
                        high = high.max(size_of("x", *s).1);
                        out.v.push(Put { r: Rect::new(left, 0, size_of(&word[..n], *s).0, size_of("x", *s).1), s: Shape::Word(word[..n].into(), *s) });
                        end(&mut out, &mut from, &mut y, &mut high);
                        word = &word[n..];
                    }
                    run += word;
                    wide = size_of(&run, *s).0 + gap;
                }
                if !run.is_empty() {
                    let h = size_of("x", *s).1;
                    high = high.max(h);
                    out.v.push(Put { r: Rect::new(x, 0, wide, h), s: Shape::Word(run, *s) });
                    x += wide;
                }
            }
            Bit::Rule => {
                out.v.push(Put { r: Rect::new(left, 0, w - left, 9), s: Shape::Rule });
                x = w;
            }
            Bit::Picture { src, alt, size, link } => {
                let have = pics.get(src).and_then(|p| p.as_ref()).map(|p| (p.0, p.1));
                if matches!(pics.get(src), Some(None)) && alt.is_empty() {
                    continue;
                }
                let (pw, ph) = picture_size(have, *size, alt, w - left);
                if x + pw > w && x > left {
                    end(&mut out, &mut from, &mut y, &mut high);
                    x = left;
                }
                high = high.max(ph + 4);
                out.v.push(Put { r: Rect::new(x, 0, pw, ph), s: Shape::Picture(src.clone(), alt.clone(), *link) });
                x += pw + 5;
            }
            Bit::Input(i) => {
                let q = &p.inputs[*i];
                let ww = q.wide.min(w - left);
                if x + ww > w && x > left {
                    end(&mut out, &mut from, &mut y, &mut high);
                    x = left;
                }
                let h = if matches!(q.what, What::Check { .. }) { 19 } else { 28 };
                high = high.max(h + 4);
                out.v.push(Put { r: Rect::new(x, 0, ww, h), s: Shape::Input(*i) });
                x += ww + 6;
            }
        }
    }
    end(&mut out, &mut from, &mut y, &mut high);
    out.high = y;
    out
}

// --- fetching ------------------------------------------------------------------------------------
struct Got {
    url: String,
    kind: String,
    body: PathBuf,
    error: String,
}

fn cache() -> PathBuf {
    let d = home().join(".cache/megabyte-web");
    let _ = sys::private(|| std::fs::create_dir_all(&d));
    d
}
fn fresh_file() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    cache().join(format!("{}-{}", std::process::id(), N.fetch_add(1, Relaxed)))
}

fn fetch(url: &str, post: Option<&str>, most: &str) -> Got {
    let mut g = Got { url: url.into(), kind: String::new(), body: PathBuf::new(), error: String::new() };
    if let Some(p) = url.strip_prefix("file://") {
        let p = PathBuf::from(decode_percent(p.split(['#', '?']).next().unwrap_or("")));
        g.kind = match p.extension().and_then(|e| e.to_str()) {
            Some("html" | "htm") => "text/html",
            Some("png" | "jpg" | "jpeg" | "gif" | "webp") => "image/x",
            _ => "text/plain",
        }
        .into();
        if !p.is_file() {
            g.error = "There is no such file.".into();
        }
        g.body = p;
        return g;
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        g.error = "This kind of address cannot be opened here.".into();
        return g;
    }
    g.body = fresh_file();
    let jar = cache().join("cookies");
    let mut c = Command::new("curl");
    c.args(["-sSLg", "--compressed", "--max-time", "60", "--connect-timeout", "20", "--proto", "=http,https", "--proto-redir", "=http,https", "--max-filesize", most]);
    c.args(["-A", "Mozilla/5.0 (X11; Linux) Megabyte/1.0", "-H", "Accept-Language: en;q=0.8, *;q=0.5", "-w", "%{url_effective}\n%{content_type}\n%{http_code}"]);
    c.arg("-b").arg(&jar).arg("-c").arg(&jar).arg("-o").arg(&g.body);
    if let Some(p) = post {
        c.args(["--data-raw", p]);
    }
    // (what comes after the # stays here)
    let (plain, mark) = url.split_once('#').map_or((url, ""), |(a, b)| (a, b));
    let o = sys::private(|| c.arg("--").arg(plain).stdin(Stdio::null()).output());
    match o {
        Ok(o) => {
            let t = String::from_utf8_lossy(&o.stdout).into_owned();
            let mut l = t.lines();
            g.url = l.next().filter(|u| !u.is_empty()).unwrap_or(plain).to_string() + if mark.is_empty() { "" } else { "#" } + mark;
            g.kind = l.next().unwrap_or("").to_string();
            if !o.status.success() {
                let e = String::from_utf8_lossy(&o.stderr);
                g.error = e.lines().last().unwrap_or("").split_once(") ").map_or(e.to_string(), |x| x.1.to_string());
            }
        }
        Err(_) => g.error = "curl is needed to open web pages.".into(),
    }
    g
}

fn body_text(g: &Got) -> String {
    let d = std::fs::read(&g.body).unwrap_or_default();
    let head = String::from_utf8_lossy(&d[..d.len().min(2048)]).to_lowercase();
    let old = [g.kind.to_lowercase(), head].iter().any(|t| ["iso-8859-1", "windows-1252", "iso-8859-15", "latin1"].iter().any(|c| t.contains(&format!("charset={}", c)) || t.contains(&format!("charset=\"{}", c))));
    if old || std::str::from_utf8(&d).is_err() && !g.kind.to_lowercase().contains("utf-8") {
        // (the letters of Windows-1252 between the control characters)
        const EXTRA: &str = "€ ‚ƒ„…†‡ˆ‰Š‹Œ Ž  ‘’“”•–—˜™š›œ žŸ";
        let x: Vec<char> = EXTRA.chars().collect();
        return d.iter().map(|b| if (0x80..0xa0).contains(b) { x[*b as usize - 0x80] } else { *b as char }).collect();
    }
    String::from_utf8_lossy(&d).into_owned()
}

enum News {
    Page(Page),
    Picture(String, Option<Picture>),
    /// Something to keep: where it is now, and what it is called.
    File(PathBuf, String),
}

// --- the window -------------------------------------------------------------------------------------
pub struct Web {
    page: Page,
    laid: Laid,
    wide: i32,
    top: i32,
    shown: i32,
    pics: HashMap<String, Option<Picture>>,
    fields: HashMap<usize, Field>,
    address: Field,
    /// Where the keys go: -1 the page, -2 the address, else an input.
    focus: i32,
    past: Vec<(String, i32)>,
    at: usize,
    news: Option<Receiver<News>>,
    loading: bool,
    said: String,
    over: String,
    ask: Option<Asking>,
    file: Option<PathBuf>,
    drag: bool,
    turn: u32,
    asks: Vec<Ask>,
    marks: Vec<(String, String)>,
}
const WEB_TOOLS: [&str; 4] = ["←", "→", "Reload", "Home"];
const TOP: i32 = 42;
/// Where the page itself begins, after the menus of its site.
const CONTENT: &str = "\u{1}main";
const HEADING: &str = "\u{1}h1";

fn marks_file() -> PathBuf {
    home().join(".config/megabyte/bookmarks")
}

impl Web {
    pub fn new(path: Option<&Path>) -> Web {
        let marks = std::fs::read_to_string(marks_file()).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).map(|(u, t)| (u.into(), t.into())).collect();
        let mut w = Web {
            page: Page::default(),
            laid: Laid::default(),
            wide: 0,
            top: 0,
            shown: 1,
            pics: HashMap::new(),
            fields: HashMap::new(),
            address: Field::default(),
            focus: -1,
            past: vec![],
            at: 0,
            news: None,
            loading: false,
            said: String::new(),
            over: String::new(),
            ask: None,
            file: None,
            drag: false,
            turn: 0,
            asks: vec![],
            marks,
        };
        // (an address comes in as a path, too)
        let url = path.map(|p| p.display().to_string());
        let url = url.map(|u| match u.find("http:/").or(u.find("https:/")) {
            Some(i) => u[i..].replacen(":/", "://", 1).replacen(":///", "://", 1),
            None => format!("file://{}", u),
        });
        let start = if Path::new(&START[7..]).exists() { START } else { "about:start" };
        w.go(&url.unwrap_or(start.into()), None);
        w
    }
    /// Open an address, as a new step in the history.
    fn go(&mut self, url: &str, post: Option<String>) {
        let same = |a: &str, b: &str| a.split('#').next() == b.split('#').next();
        if post.is_none() && url.contains('#') && same(url, &self.page.url) && !self.page.bits.is_empty() {
            return self.jump(url);
        }
        if let Some(p) = self.past.get_mut(self.at) {
            p.1 = self.top;
        }
        self.past.truncate(self.at + 1);
        self.past.push((url.into(), 0));
        self.at = self.past.len() - 1;
        self.load(url, post);
    }
    fn jump(&mut self, url: &str) {
        let mark = decode_percent(url.split_once('#').map_or("", |m| m.1));
        if let Some(y) = self.laid.anchors.get(&mark) {
            self.top = *y;
            self.keep();
        }
    }
    fn load(&mut self, url: &str, post: Option<String>) {
        self.loading = true;
        self.said = format!("Opening {}…", url);
        self.address = Field::new(if url == START { "" } else { url });
        self.address.all = false;
        self.focus = -1;
        let (tx, rx) = channel();
        self.news = Some(rx);
        let url = url.to_string();
        std::thread::spawn(move || {
            if url == "about:start" {
                let _ = tx.send(News::Page(read_html("<title>Start</title><h1>Megabyte</h1><p>Type an address or words to look for above.</p>", &url)));
                return;
            }
            let g = fetch(&url, post.as_deref(), "60000000");
            let kind = g.kind.to_lowercase();
            let page = if !g.error.is_empty() {
                let e = g.error.replace('<', "&lt;");
                let mut p = read_html(&format!("<title>Not found</title><h1>This page did not open</h1><p>{}</p><p>{}</p>", e, g.url.replace('<', "&lt;")), &g.url);
                p.url = g.url.clone();
                p
            } else if kind.contains("html") {
                read_html(&body_text(&g), &g.url)
            } else if kind.starts_with("image/") {
                Page { url: g.url.clone(), title: g.url.rsplit('/').next().unwrap_or("").into(), bits: vec![Bit::Line(0, 0), Bit::Picture { src: g.url.clone(), alt: "This picture cannot be shown".into(), size: (0, 0), link: None }], ..Default::default() }
            } else if kind.starts_with("text/") || kind.contains("json") || kind.contains("xml") {
                read_text(&body_text(&g), &g.url)
            } else {
                let name = decode_percent(g.url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or(""));
                let _ = tx.send(News::File(g.body, name));
                return;
            };
            if g.body.starts_with(cache()) {
                let _ = std::fs::remove_file(&g.body);
            }
            let mut pics: Vec<String> = vec![];
            for b in &page.bits {
                if let Bit::Picture { src, .. } = b {
                    if !pics.contains(src) && pics.len() < 60 {
                        pics.push(src.clone());
                    }
                }
            }
            if tx.send(News::Page(page)).is_err() {
                return;
            }
            // the pictures, a few at a time
            let todo = std::sync::Arc::new(std::sync::Mutex::new(pics.into_iter()));
            for _ in 0..4 {
                let (todo, tx) = (todo.clone(), tx.clone());
                std::thread::spawn(move || loop {
                    let Some(src) = todo.lock().ok().and_then(|mut t| t.next()) else { return };
                    let g = fetch(&src, None, "8000000");
                    let p = if g.error.is_empty() { decode(&g.body, 1000, 2000) } else { None };
                    if g.body.starts_with(cache()) {
                        let _ = std::fs::remove_file(&g.body);
                    }
                    if tx.send(News::Picture(src, p)).is_err() {
                        return;
                    }
                });
            }
        });
    }
    fn step(&mut self, n: i32) {
        let to = self.at as i32 + n;
        if (0..self.past.len() as i32).contains(&to) {
            self.past[self.at].1 = self.top;
            self.at = to as usize;
            let u = self.past[self.at].0.clone();
            self.load(&u, None);
        }
    }
    fn keep(&mut self) {
        self.top = self.top.clamp(0, (self.laid.high + 40 - self.shown).max(0));
    }
    fn view(r: Rect) -> Rect {
        Rect::new(0, TOP, r.w, r.h - TOP - 22)
    }
    fn page_x(&self, r: Rect) -> i32 {
        // (lines that are too long are hard to read)
        ((r.w - self.wide) / 2).max(16)
    }
    fn follow(&mut self, i: u32) {
        let Some(u) = self.page.links.get(i as usize).cloned() else { return };
        if let Some(a) = u.strip_prefix("mailto:") {
            self.asks.push(Ask::Clip(a.into()));
            self.said = format!("{} is copied: paste it into a new email.", a);
        } else if u.starts_with("javascript:") {
            self.said = "This link needs a script. Try the text browser.".into();
        } else {
            self.go(&u, None);
        }
    }
    fn submit(&mut self, form: usize, by: Option<usize>) {
        let Some(f) = self.page.forms.get(form).cloned() else { return };
        let mut v = vec![];
        for (i, q) in self.page.inputs.iter().enumerate().filter(|(_, q)| q.form == form && !q.name.is_empty()) {
            let t = match &q.what {
                What::Text { .. } => self.fields.get(&i).map_or(q.value.clone(), Field::get),
                What::Check { on: false, .. } => continue,
                What::Choice { list, sel } => list.get(*sel).map_or(String::new(), |l| l.0.clone()),
                What::Submit if by != Some(i) => continue,
                _ => q.value.clone(),
            };
            v.push(format!("{}={}", encode(&q.name), encode(&t)));
        }
        let q = v.join("&");
        if f.post {
            self.go(&f.action, Some(q));
        } else {
            let to = format!("{}?{}", f.action.split(['?', '#']).next().unwrap_or(""), q);
            self.go(&to, None);
        }
    }
    /// What is there: its shape, seen from the top left corner.
    fn hit(&self, r: Rect, x: i32, y: i32) -> Option<&Put> {
        if !Web::view(r).contains(x, y) {
            return None;
        }
        let (x, y) = (x - self.page_x(r), y - TOP - 14 + self.top);
        self.laid.v.iter().find(|p| p.r.contains(x, y))
    }
    fn news(&mut self, n: News) {
        match n {
            News::Page(p) => {
                self.loading = false;
                self.said.clear();
                self.over.clear();
                self.pics.clear();
                self.fields = p.inputs.iter().enumerate().filter_map(|(i, q)| match q.what {
                    What::Text { hidden } => {
                        let mut f = Field::new(&q.value);
                        (f.hidden, f.all) = (hidden, false);
                        Some((i, f))
                    }
                    _ => None,
                }).collect();
                self.page = p;
                self.address = Field::new(if self.page.url == START { "" } else { &self.page.url });
                self.address.all = false;
                if let Some(h) = self.past.get_mut(self.at) {
                    h.0 = self.page.url.clone();
                    self.top = h.1;
                }
                self.lay();
                if self.top == 0 && self.page.url.contains('#') {
                    let u = self.page.url.clone();
                    self.jump(&u);
                } else if self.top == 0 {
                    // a long menu first: begin below it (it is still there, further up)
                    let at = self.laid.anchors.get(CONTENT).or(self.laid.anchors.get(HEADING)).copied().unwrap_or(0);
                    if at > 260 {
                        self.top = at;
                        self.keep();
                    }
                }
            }
            News::Picture(src, p) => {
                self.pics.insert(src, p);
                self.lay();
            }
            News::File(p, name) => {
                self.loading = false;
                let name: String = name.trim_start_matches('.').chars().filter(|c| !c.is_control() && *c != '/').take(120).collect();
                let name = if name.is_empty() { "download".into() } else { name };
                let size = std::fs::metadata(&p).map_or(0, |m| m.len());
                self.said = "This is a file, not a page.".into();
                self.file = Some(p);
                self.over = name.clone();
                self.ask = asking("file", &["--title", "A file", "--yes-label", "Save", "--no-label", "No", "--yesno", &format!("Save {} ({}) in Downloads?", name.replace('\\', "/"), crate::natives::size_text(size)), "0", "0"]);
            }
        }
    }
    fn lay(&mut self) {
        self.laid = lay(&self.page, self.wide.max(100), &self.pics);
    }
    fn answers(&mut self) {
        let Some((what, code, _)) = answered(&mut self.ask) else { return };
        if what == "file" {
            let (Some(p), name) = (self.file.take(), std::mem::take(&mut self.over)) else { return };
            if code == 0 {
                let d = home().join("Downloads");
                let _ = std::fs::create_dir_all(&d);
                let to = (1..999).map(|i| d.join(if i == 1 { name.clone() } else { format!("{} {}", i, name) })).find(|p| !p.exists()).unwrap_or(d.join(&name));
                let ok = std::fs::rename(&p, &to).or_else(|_| std::fs::copy(&p, &to).map(|_| ()));
                self.said = if ok.is_ok() { format!("Saved: {}", to.display()) } else { "It could not be saved.".into() };
            }
            if p.starts_with(cache()) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    fn menu_items(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = self.marks.iter().rev().take(18).map(|(u, t)| (fit(t, 260), format!("go {}", u))).collect();
        v.push(("Open in the Browser".into(), "browser".into()));
        v.push(("Open in the text browser".into(), "text".into()));
        v.push(("Copy this address".into(), "copy".into()));
        v
    }
    fn right(r: Rect, i: i32) -> Rect {
        Rect::new(r.w - 76 + i * 36, 8, 32, 26)
    }
    fn bar(r: Rect) -> Rect {
        Rect::new(196, 6, r.w - 196 - 84, 30)
    }
}

impl Native for Web {
    fn title(&self) -> String {
        if self.page.title.is_empty() { "Web".into() } else { self.page.title.clone() }
    }
    fn size(&self) -> (i32, i32) {
        (900, 600)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let me = Rect::new(0, 0, r.w, r.h);
        let wide = (r.w - 40).min(780);
        self.shown = r.h - TOP - 22;
        if wide != self.wide {
            self.wide = wide;
            self.lay();
            self.keep();
        }
        c.fill(r, l.panel);
        draw_tools(c, r, &WEB_TOOLS, 8, l, |_| false);
        self.address.draw(c, Web::bar(me).shift(r.x, r.y), l, self.focus == -2 && self.ask.is_none());
        if self.address.text.is_empty() {
            c.text(r.x + 208, r.y + 13, "An address, or words to look for", l.dim);
        }
        for (i, t) in ["♥", "≡"].iter().enumerate() {
            let on = i == 0 && self.marks.iter().any(|m| m.0 == self.page.url);
            button(c, Web::right(me, i as i32).shift(r.x, r.y), t, l, on);
        }
        let v = Web::view(me).shift(r.x, r.y);
        c.fill(v, l.well);
        c.fill(Rect::new(v.x, v.y, v.w, 1), l.line);
        let old = c.push_clip(Rect::new(v.x, v.y + 1, v.w, v.h - 1));
        let (px, py) = (r.x + self.page_x(me), v.y + 14 - self.top);
        let link = if crate::gfx::luma(l.well) > 128 { mix(l.accent, 0, 50) } else { mix(l.accent, 0xffffff, 40) };
        let plain = mix(l.text, l.well, 35);
        for p in &self.laid.v {
            let q = p.r.shift(px, py);
            if q.bottom() < v.y || q.y > v.bottom() {
                continue;
            }
            match &p.s {
                Shape::Word(t, s) => {
                    let ink = if s.link.is_some() { link } else if s.dim { l.dim } else if s.bold || s.head > 0 { l.text } else { plain };
                    if s.mono {
                        t.chars().enumerate().filter(|(_, ch)| *ch != ' ').for_each(|(i, ch)| c.cell(q.x + i as i32 * 8, q.y + 1, ch, ink, None, false));
                    } else {
                        crate::words::raw(|| c.text_big(q.x, q.y + 1, t, ink, if s.head > 0 { 2 } else { 1 }));
                    }
                    if s.link.is_some() {
                        let w = size_of(t.trim_end_matches(' '), *s).0;
                        c.dither(Rect::new(q.x, q.bottom() - 1, w, 1), link, 10);
                    }
                }
                Shape::Rule => c.fill(Rect::new(q.x, q.y + 4, q.w, 1), mix(l.well, l.dim, 130)),
                Shape::Picture(src, alt, at) => match self.pics.get(src) {
                    Some(Some((w, h, d))) => {
                        c.stretch(d, *w, *h, q);
                        if at.is_some() && self.page.links.get(at.unwrap_or(0) as usize) == Some(&self.over) {
                            c.frame(q, 2, l.accent);
                        }
                    }
                    s => {
                        c.frame(q, 1, mix(l.well, l.dim, 110));
                        crate::words::raw(|| c.text_fit(q.x + 8, q.y + 5, q.w - 14, if s.is_none() && alt.is_empty() { "…" } else { alt }, if at.is_some() { link } else { l.dim }));
                    }
                },
                Shape::Input(i) => {
                    let n = &self.page.inputs[*i];
                    match &n.what {
                        What::Text { .. } => {
                            if let Some(f) = self.fields.get(i) {
                                f.draw(c, q, l, self.focus == *i as i32);
                            }
                        }
                        What::Submit => button(c, q, &n.value, l, false),
                        What::Check { on, one } => {
                            let b = Rect::new(q.x + 2, q.y + 2, 15, 15);
                            c.chip(b, l.dim);
                            c.chip_in(b, 2, l.panel);
                            if *on {
                                if *one { c.round(b.inset(4), 4, l.accent) } else { c.fill(b.inset(4), l.accent) }
                            }
                        }
                        What::Choice { list, sel } => {
                            button(c, q, "", l, false);
                            c.text_fit(q.x + 10, q.y + 6, q.w - 32, list.get(*sel).map_or("", |x| &x.1), l.text);
                            c.text(q.right() - 16, q.y + 6, "↓", l.dim);
                        }
                        What::Hidden => {}
                    }
                }
            }
        }
        c.set_clip(old);
        let all = self.laid.high + 40;
        crate::natives::scroll_mark(c, Rect::new(v.right() - 8, v.y + 1, 8, v.h - 1), self.top, self.shown, all, l);
        let y = r.bottom() - 22;
        c.fill(Rect::new(r.x, y, r.w, 1), l.line);
        if self.loading {
            for i in 0..5 {
                c.fill(Rect::new(r.right() - 60 + i * 10, y + 8, 7, 7), if i as u32 == self.turn / 2 % 5 { l.accent } else { mix(l.panel, l.dim, 80) });
            }
        }
        c.text_fit(r.x + 10, y + 4, r.w - 90, if self.over.is_empty() { &self.said } else { &self.over }, l.dim);
        if let Some(a) = &mut self.ask {
            a.form.draw(c, r, l);
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.key(k);
            self.answers();
            return used;
        }
        let ctrl = k.mods & CTRL != 0;
        match k.sym {
            Sym::Char('l') if ctrl => {
                self.focus = -2;
                self.address.all = !self.address.text.is_empty();
                return true;
            }
            Sym::Char('r') if ctrl => {
                let u = self.page.url.clone();
                self.load(&u, None);
                return true;
            }
            Sym::Char('d') if ctrl => return self.mouse_right(0),
            Sym::F(5) => {
                let u = self.page.url.clone();
                self.load(&u, None);
                return true;
            }
            Sym::Left if k.mods & ALT != 0 => {
                self.step(-1);
                return true;
            }
            Sym::Right if k.mods & ALT != 0 => {
                self.step(1);
                return true;
            }
            Sym::Esc => {
                self.focus = -1;
                return true;
            }
            _ => {}
        }
        if self.focus == -2 {
            if k.sym == Sym::Enter {
                let u = meant(&self.address.get());
                if !self.address.text.is_empty() {
                    self.go(&u, None);
                }
                return true;
            }
            return self.address.key(k);
        }
        if self.focus >= 0 {
            let i = self.focus as usize;
            match k.sym {
                Sym::Enter => self.submit(self.page.inputs[i].form, None),
                Sym::Tab => {
                    let mut v: Vec<usize> = self.fields.keys().copied().collect();
                    v.sort();
                    let n = v.iter().position(|k| *k == i).map_or(0, |p| (p + 1) % v.len());
                    self.focus = v[n] as i32;
                }
                _ => return self.fields.get_mut(&i).is_some_and(|f| f.key(k)),
            }
            return true;
        }
        match k.sym {
            Sym::Up => self.top -= 38,
            Sym::Down => self.top += 38,
            Sym::PageUp => self.top -= self.shown - 40,
            Sym::PageDown | Sym::Char(' ') => self.top += self.shown - 40,
            Sym::Home => self.top = 0,
            Sym::End => self.top = i32::MAX / 2,
            Sym::Backspace => self.step(-1),
            Sym::Tab => {
                self.focus = self.fields.keys().min().map_or(-2, |i| *i as i32);
            }
            Sym::Char('g') => self.focus = -2,
            _ => return false,
        }
        self.keep();
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.answers();
            return used;
        }
        match m {
            Mouse::Wheel(n) => {
                self.top += n * 24;
                self.keep();
            }
            Mouse::Move if self.drag => {
                let v = Web::view(r);
                self.top = ((y - v.y) as i64 * (self.laid.high + 40) as i64 / v.h.max(1) as i64) as i32 - self.shown / 2;
                self.keep();
            }
            Mouse::Move => {
                let to = match self.hit(r, x, y).map(|p| &p.s) {
                    Some(Shape::Word(_, Style { link: Some(i), .. }) | Shape::Picture(_, _, Some(i))) => self.page.links.get(*i as usize).cloned().unwrap_or_default(),
                    _ => String::new(),
                };
                return std::mem::replace(&mut self.over, to.clone()) != to;
            }
            Mouse::Up(_) => {
                self.drag = false;
                return false;
            }
            Mouse::Down(1) | Mouse::Double | Mouse::Down(2) => {
                if let Some(i) = tool_at(&WEB_TOOLS, 8, x, y) {
                    match i {
                        0 => self.step(-1),
                        1 => self.step(1),
                        2 => {
                            let u = self.page.url.clone();
                            self.load(&u, None);
                        }
                        _ => self.go(if Path::new(&START[7..]).exists() { START } else { "about:start" }, None),
                    }
                    return true;
                }
                if let Some(i) = (0..2).find(|i| Web::right(r, *i).contains(x, y)) {
                    return self.mouse_right(i);
                }
                if Web::bar(r).contains(x, y) {
                    if self.focus != -2 {
                        self.address.all = !self.address.text.is_empty();
                    } else {
                        self.address.click(x - 196, Web::bar(r).w);
                    }
                    self.focus = -2;
                    return true;
                }
                self.focus = -1;
                if Web::view(r).contains(x, y) && x > r.w - 12 {
                    self.drag = true;
                    return self.mouse(Mouse::Move, x, y, r);
                }
                let px = self.page_x(r);
                let hit = self.hit(r, x, y).map(|p| (p.r, match &p.s {
                    Shape::Word(_, s) => (s.link, None),
                    Shape::Picture(_, _, l) => (*l, None),
                    Shape::Input(i) => (None, Some(*i)),
                    Shape::Rule => (None, None),
                }));
                match hit {
                    Some((_, (Some(l), _))) => self.follow(l),
                    Some((q, (_, Some(i)))) => {
                        let form = self.page.inputs[i].form;
                        let name = self.page.inputs[i].name.clone();
                        match &mut self.page.inputs[i].what {
                            What::Submit => self.submit(form, Some(i)),
                            What::Text { .. } => {
                                self.focus = i as i32;
                                if let Some(f) = self.fields.get_mut(&i) {
                                    f.click(x - px - q.x, q.w);
                                }
                            }
                            What::Check { on, one: false } => *on = !*on,
                            What::Check { .. } => {
                                for (k, n) in self.page.inputs.iter_mut().enumerate().filter(|(_, n)| n.form == form && n.name == name) {
                                    if let What::Check { on, one: true } = &mut n.what {
                                        *on = k == i;
                                    }
                                }
                            }
                            What::Choice { list, .. } => {
                                self.asks.push(Ask::Menu(list.iter().enumerate().take(25).map(|(k, o)| (o.1.clone(), format!("opt {} {}", i, k))).collect()));
                            }
                            What::Hidden => {}
                        }
                    }
                    _ => {}
                }
            }
            Mouse::Down(3) => self.asks.push(Ask::Menu(self.menu_items())),
            _ => return false,
        }
        true
    }
    fn menu(&mut self, a: &str) {
        let (what, rest) = a.split_once(' ').unwrap_or((a, ""));
        match what {
            "go" => self.go(rest, None),
            "text" => self.asks.push(Ask::Run("Web".into(), "Web (text)".into(), vec!["elinks".into(), self.page.url.clone()])),
            "browser" => self.asks.push(Ask::With("mb:browser", self.page.url.clone().into())),
            "copy" => self.asks.push(Ask::Clip(self.page.url.clone())),
            "opt" => {
                let n: Vec<usize> = rest.split(' ').filter_map(|v| v.parse().ok()).collect();
                if let [i, k] = n[..] {
                    if let Some(What::Choice { list, sel }) = self.page.inputs.get_mut(i).map(|q| &mut q.what) {
                        *sel = k.min(list.len().saturating_sub(1));
                    }
                }
            }
            _ => {}
        }
    }
    fn tick(&mut self) -> bool {
        self.turn += 1;
        let mut again = self.loading;
        while let Some(n) = self.news.as_ref().and_then(|n| n.try_recv().ok()) {
            self.news(n);
            again = true;
        }
        again
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn paste(&mut self, t: &str) -> bool {
        let t = t.lines().next().unwrap_or("");
        match self.focus {
            -2 => self.address.insert(t),
            i if i >= 0 => {
                if let Some(f) = self.fields.get_mut(&(i as usize)) {
                    f.insert(t);
                }
            }
            _ => {
                self.address = Field::new(t);
                self.focus = -2;
            }
        }
        true
    }
    fn copy(&self) -> Option<String> {
        match self.focus {
            -2 => Some(self.address.get()),
            i if i >= 0 => self.fields.get(&(i as usize)).filter(|f| !f.hidden).map(Field::get),
            _ => None,
        }
    }
    fn dump(&self) -> String {
        if let Some(a) = &self.ask {
            return a.form.dump();
        }
        let mut t = format!("[{}] {}\n", self.page.title, self.page.url);
        let mut y = 0;
        for p in &self.laid.v {
            if p.r.y > y + 10 {
                t.push('\n');
            }
            y = p.r.y;
            if let Shape::Word(w, _) = &p.s {
                t += w;
            }
        }
        t + "\n" + &self.said
    }
}

impl Web {
    fn mouse_right(&mut self, i: i32) -> bool {
        if i == 1 {
            self.asks.push(Ask::Menu(self.menu_items()));
            return true;
        }
        let u = self.page.url.clone();
        let had = self.marks.len();
        self.marks.retain(|m| m.0 != u);
        if self.marks.len() == had {
            self.marks.push((u, self.title().replace(['\t', '\n'], " ")));
            self.said = "Kept: it is in the menu ≡".into();
        } else {
            self.said = "No longer kept".into();
        }
        let f = marks_file();
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, self.marks.iter().map(|(u, t)| format!("{}\t{}\n", u, t)).collect::<String>());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let b = "https://a.org/x/y.html?q=1#z";
        for (to, r) in [
            ("b.html", "https://a.org/x/b.html"), ("/c", "https://a.org/c"), ("../d/", "https://a.org/d/"), ("//e.org/f", "https://e.org/f"), ("?p=2", "https://a.org/x/y.html?p=2"), ("#t", "https://a.org/x/y.html?q=1#t"),
            ("http://g.org", "http://g.org"), ("mailto:me@x.org", "mailto:me@x.org"), ("h?u=http://i.org/", "https://a.org/x/h?u=http://i.org/"), ("../../../j", "https://a.org/j"), (".", "https://a.org/x/"),
        ] {
            assert_eq!(join(b, to), r, "{}", to);
        }
        assert_eq!(join("https://a.org", "b"), "https://a.org/b");
        for (t, r) in [("debian.org", "https://debian.org"), ("old mice", "https://lite.duckduckgo.com/lite/?q=old+mice"), ("mice", "https://lite.duckduckgo.com/lite/?q=mice"), ("/etc/hosts", "file:///etc/hosts"), ("localhost:80/x", "https://localhost:80/x"), ("3.5", "https://lite.duckduckgo.com/lite/?q=3.5")] {
            assert_eq!(meant(t), r, "{}", t);
        }
        assert_eq!(encode("a b&ü"), "a+b%26%C3%BC");
        assert_eq!(decode_percent("a%20b%"), "a b%");
    }

    fn text(p: &Page) -> String {
        let mut t = String::new();
        for b in &p.bits {
            match b {
                Bit::Text(s, _) => t += s,
                Bit::Line(..) => t.push('\n'),
                Bit::Dot(d) => t += &format!("{} ", d),
                Bit::Rule => t += "---",
                Bit::Picture { alt, .. } => t += &format!("[{}]", alt),
                Bit::Input(i) => t += &format!("<{}>", p.inputs[*i].name),
                Bit::Anchor(_) => {}
            }
        }
        t
    }

    #[test]
    fn a_letter_in_html() {
        let html = r#"<html><head><style>p{color:red}</style></head><body>
            <h1>Hello</h1><p>Your <b>order</b> is <span style="color:#c00; font-weight:normal">late</span>.</p>
            <p><font color="navy">Blue words</font> and <a href="https://shop.example/track?id=1">track it</a>.</p>
            <img src="https://tracker.example/open.gif" width="1" height="1">
            <img src="https://shop.example/logo.png" alt="Shop logo">
            <p style="font-weight:bold">Thanks</p><p>after</p></body></html>"#;
        let mut r = Rich::new(html);
        assert!(!r.empty());
        let words = |r: &Rich| r.page.bits.iter().filter_map(|b| if let Bit::Text(t, s) = b { Some((t.trim().to_string(), *s)) } else { None }).collect::<Vec<_>>();
        let v = words(&r);
        let get = |w: &str| v.iter().find(|(t, _)| t == w).map(|x| x.1).unwrap_or_else(|| panic!("{} is missing: {:?}", w, v));
        // headings, bold, colours, and where they end
        assert_eq!(get("Hello").head, 2);
        assert!(get("order").bold);
        assert_eq!(get("late").ink, Some(0xcc0000));
        assert_eq!(get("Blue words").ink, Some(0x000080));
        assert!(get("Thanks").bold && !get("after").bold && get("after").ink.is_none());
        // the style sheet is not text
        assert!(!v.iter().any(|(t, _)| t.contains("color:red")));
        // nothing is fetched: the 1x1 tracker is left out, the logo is only its words
        assert!(r.pics.values().all(|p| p.is_none()));
        let mut c = Canvas::new(600, 400);
        let l = crate::look::LOOKS[0];
        r.draw(&mut c, Rect::new(0, 0, 600, 400), &l);
        assert!(r.laid.v.iter().any(|p| matches!(&p.s, Shape::Picture(_, alt, _) if alt == "Shop logo")));
        assert!(!r.laid.v.iter().any(|p| matches!(&p.s, Shape::Picture(_, alt, _) if alt.is_empty())));
        // the link is found under its words, and only there
        let q = r.laid.v.iter().find(|p| matches!(&p.s, Shape::Word(t, s) if s.link.is_some() && t.contains("track"))).unwrap().r;
        let at = (q.x + RICH_PAD.0 + 3, q.y + RICH_PAD.1 + 5);
        assert_eq!(r.link_at(at.0, at.1).as_deref(), Some("https://shop.example/track?id=1"));
        assert!(r.hover(at.0, at.1) && r.over.starts_with("https://shop"));
        assert_eq!(r.link_at(2, 2), None);
        // a letter that is only a picture has nothing to show
        assert!(Rich::new("<img src=x.png>").empty());
    }

    #[test]
    fn colours() {
        assert_eq!(colour("#fff"), Some(0xffffff));
        assert_eq!(colour("#1A2b3C"), Some(0x1a2b3c));
        assert_eq!(colour("rgb(255, 0, 10)"), Some(0xff000a));
        assert_eq!(colour("Navy"), Some(0x000080));
        assert_eq!(colour("inherit"), None);
        assert_eq!(css_value("font-size: 2em; color: #c00 !important", "color").as_deref(), Some("#c00"));
        assert_eq!(css_value("background-color:#000", "color"), None);
    }

    #[test]
    fn html() {
        let p = read_html("<!doctype html><html><head><title> A &amp;\n B</title><style>p{}</style><script>if (a<b) '<p>'</script></head><body><h1>Big</h1><p>One  <b>two</b>\nthree&nbsp;&eacute;&#33; <a href='x.html'>li<i>nk</i></a>.<p>Next<br>line<ul><li>a<li>b<ul><li>c</ul></ul><ol start=3><li>d</ol><!-- no --><pre>x  y\n z</pre><hr><img src=p.png alt='A pic'><div style='display: none'><div>gone</div>gone</div>5 < 6</body>", "https://a.org/");
        assert_eq!(p.title, "A & B");
        assert_eq!(text(&p), "\nBig\nOne two three\u{a0}é! link.\nNext\nline\n• a\n• b\n• c\n3. d\nx  y\n z\n---\n[A pic]5 < 6");
        assert_eq!(p.links, ["https://a.org/x.html"]);
    }

    #[test]
    fn forms_say_what_was_chosen() {
        let p = read_html("<form action=/s><input name=q value='a b'><input type=hidden name=h value=1><input type=checkbox name=c checked><input type=checkbox name=d><select name=s><option value=1>One<option selected>Two</select><button>Go <b>now</b></button></form>", "https://a.org/x");
        assert_eq!(p.inputs.len(), 6);
        assert!(!text(&p).contains("Two"));
        let mut w = Web { page: p, ..blank() };
        w.submit(0, Some(5));
        assert_eq!(w.past.last().unwrap().0, "https://a.org/s?q=a+b&h=1&c=on&s=Two");
    }

    fn blank() -> Web {
        Web { page: Page::default(), laid: Laid::default(), wide: 0, top: 0, shown: 100, pics: HashMap::new(), fields: HashMap::new(), address: Field::default(), focus: -1, past: vec![("x".into(), 0)], at: 0, news: None, loading: false, said: String::new(), over: String::new(), ask: None, file: None, drag: false, turn: 0, asks: vec![], marks: vec![] }
    }

    #[test]
    fn lines_break_and_links_are_found() {
        let p = read_html(&format!("<p>{}<a href=/l>the link</a> {}</p><p id=end>end</p>", "word ".repeat(60), "x".repeat(400)), "https://a.org/");
        let l = lay(&p, 300, &HashMap::new());
        assert!(l.v.iter().all(|q| q.r.right() <= 302 && q.r.h == 19), "{:?}", l.v.iter().map(|q| q.r).max_by_key(|r| r.right()));
        assert!(l.high > 200 && l.anchors["end"] > 150);
        let mut w = Web { page: p, ..blank() };
        let r = Rect::new(0, 0, 340, 400);
        w.draw(&mut Canvas::new(340, 400), r, &crate::look::LOOKS[1]);
        let q = w.laid.v.iter().find(|q| matches!(&q.s, Shape::Word(_, s) if s.link.is_some())).unwrap().r;
        let (x, y) = (w.page_x(r) + q.x + 4, TOP + 14 + q.y + 6 - w.top);
        assert!(w.mouse(Mouse::Move, x, y, r));
        assert_eq!(w.over, "https://a.org/l");
        w.key(&Key::parse("end").unwrap());
        assert!(w.top > 0);
    }

    #[test]
    fn broken_pages_do_no_harm() {
        for t in ["<", "<a", "<a href=", "<a href='x", "</", "<!--", "<b></i></b></b>", "&#x110000;&;&foo", "<select><option>", "<table><td><tr>", "<script>", "</ul></ul>", "é<ü>", "<img src='ü", "<p style='display:none'"] {
            let p = read_html(t, "https://a.org/");
            lay(&p, 200, &HashMap::new());
        }
    }
}
