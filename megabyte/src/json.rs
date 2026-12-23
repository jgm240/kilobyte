//! Just enough JSON for the requests programs send (deskrun.py, fbwin.py).
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<Json>),
    Map(HashMap<String, Json>),
}

impl Json {
    pub fn parse(s: &str) -> Option<Json> {
        let mut p = Parser { s: s.as_bytes(), i: 0 };
        let v = p.value(0)?;
        p.space();
        (p.i == p.s.len()).then_some(v)
    }
    pub fn get(&self, k: &str) -> &Json {
        match self {
            Json::Map(m) => m.get(k).unwrap_or(&Json::Null),
            _ => &Json::Null,
        }
    }
    /// As text: strings and numbers; anything else is empty.
    pub fn text(&self) -> String {
        match self {
            Json::Str(s) => s.clone(),
            Json::Num(n) => n.to_string(),
            _ => String::new(),
        }
    }
    pub fn int(&self) -> i64 {
        match self {
            Json::Num(n) => *n as i64,
            Json::Str(s) => s.parse().unwrap_or(0),
            _ => 0,
        }
    }
    pub fn texts(&self) -> Vec<String> {
        match self {
            Json::List(l) => l.iter().map(|v| v.text()).collect(),
            _ => vec![],
        }
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|b| b.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, b: u8) -> Option<()> {
        self.space();
        (self.s.get(self.i) == Some(&b)).then(|| self.i += 1)
    }
    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.s[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }
    fn value(&mut self, deep: usize) -> Option<Json> {
        self.space();
        if deep > 20 {
            return None;
        }
        match *self.s.get(self.i)? {
            b'n' => self.word("null", Json::Null),
            b't' => self.word("true", Json::Bool(true)),
            b'f' => self.word("false", Json::Bool(false)),
            b'"' => self.string().map(Json::Str),
            b'[' => {
                self.i += 1;
                let mut l = vec![];
                if self.eat(b']').is_some() {
                    return Some(Json::List(l));
                }
                loop {
                    l.push(self.value(deep + 1)?);
                    if self.eat(b',').is_none() {
                        self.eat(b']')?;
                        return Some(Json::List(l));
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut m = HashMap::new();
                if self.eat(b'}').is_some() {
                    return Some(Json::Map(m));
                }
                loop {
                    self.space();
                    let k = self.string()?;
                    self.eat(b':')?;
                    m.insert(k, self.value(deep + 1)?);
                    if self.eat(b',').is_none() {
                        self.eat(b'}')?;
                        return Some(Json::Map(m));
                    }
                }
            }
            _ => {
                let from = self.i;
                while self.s.get(self.i).is_some_and(|b| b"+-.eE0123456789".contains(b)) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[from..self.i]).ok()?.parse().ok().map(Json::Num)
            }
        }
    }
    fn hex4(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(h, 16).ok()
    }
    fn string(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut out: Vec<u8> = vec![];
        loop {
            let b = *self.s.get(self.i)?;
            self.i += 1;
            match b {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.s.get(self.i)?;
                    self.i += 1;
                    let c = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\x08',
                        b'f' => '\x0c',
                        b'u' => {
                            let mut v = self.hex4()?;
                            if (0xd800..0xdc00).contains(&v) && self.s.get(self.i) == Some(&b'\\') && self.s.get(self.i + 1) == Some(&b'u') {
                                self.i += 2;
                                v = 0x10000 + ((v - 0xd800) << 10) + self.hex4()?.wrapping_sub(0xdc00) % 0x400;
                            }
                            char::from_u32(v).unwrap_or('\u{fffd}')
                        }
                        e => e as char,
                    };
                    out.extend(c.to_string().bytes());
                }
                b => out.push(b),
            }
        }
    }
}

/// Text as JSON has it, with its quotes.
pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 32 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_understood() {
        let j = Json::parse(r#"{"run": "window", "argv": ["a", "b\n\u00e9\ud83d\ude00"], "n": -1.5e1, "x": null, "e": {}, "l": []}"#).unwrap();
        assert_eq!(j.get("run").text(), "window");
        assert_eq!(j.get("argv").texts(), ["a", "b\né😀"]);
        assert_eq!(j.get("n").int(), -15);
        assert_eq!(j.get("missing"), &Json::Null);
        let t = "a \"b\" \\ c\n\x1b é";
        assert_eq!(Json::parse(&quote(t)).unwrap().text(), t);
        for bad in ["", "{", "[1,", "\"abc", "{\"a\" 1}", "nul", "[1] x", "\"\\u12\"", &"[".repeat(99)] {
            assert_eq!(Json::parse(bad), None, "{}", bad);
        }
    }
}
