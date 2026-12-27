//! Keys: what they mean in the console's keyboard layout (the one chosen in
//! Settings, whatever it is), and what a program in a terminal gets for them.
use crate::sys;
use std::os::fd::RawFd;

pub type Mods = u8;
pub const SHIFT: Mods = 1;
pub const ALTGR: Mods = 2;
pub const CTRL: Mods = 4;
pub const ALT: Mods = 8;
pub const SUPER: Mods = 16;

/// Keys with a picture on them, such as those at the top of a Mac's keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Dimmer,
    Brighter,
    /// The same for the light under the keys.
    KeysDimmer,
    KeysBrighter,
    /// All windows at once.
    Windows,
    Search,
    /// Speak instead of typing.
    Speak,
    /// Do not disturb.
    Quiet,
    Before,
    Play,
    Next,
}
/// By the kernel's number.
pub fn extra(code: u16) -> Option<Extra> {
    Some(match code {
        224 => Extra::Dimmer,
        225 => Extra::Brighter,
        229 => Extra::KeysDimmer,
        230 => Extra::KeysBrighter,
        120 => Extra::Windows,
        217 => Extra::Search,
        // the microphone; a Mac's key for dictation says the same (hid-apple.c)
        248 | 582 | 586 => Extra::Speak,
        // a moon: "sleep" says the kernel for it on a Mac
        142 | 591 => Extra::Quiet,
        165 => Extra::Before,
        164 => Extra::Play,
        163 => Extra::Next,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sym {
    None,
    Char(char),
    Dead(char),
    Enter,
    Backspace,
    Tab,
    Esc,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
    Print,
    Mute,
    VolumeDown,
    VolumeUp,
    Extra(Extra),
    Super,
    Alt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub sym: Sym,
    pub mods: Mods,
    pub repeat: bool,
}

impl Key {
    pub fn plain(sym: Sym) -> Key {
        Key { sym, mods: 0, repeat: false }
    }
    /// "ctrl+shift+c", "super+left", "f5", "a": for scripts and tests.
    pub fn parse(s: &str) -> Option<Key> {
        let mut mods = 0;
        let parts: Vec<&str> = if s == "+" { vec!["+"] } else { s.split('+').collect() };
        let (last, front) = parts.split_last()?;
        for m in front {
            mods |= match *m {
                "ctrl" => CTRL,
                "alt" => ALT,
                "shift" => SHIFT,
                "super" => SUPER,
                _ => return None,
            };
        }
        let sym = match *last {
            "enter" => Sym::Enter,
            "backspace" => Sym::Backspace,
            "tab" => Sym::Tab,
            "esc" => Sym::Esc,
            "up" => Sym::Up,
            "down" => Sym::Down,
            "left" => Sym::Left,
            "right" => Sym::Right,
            "home" => Sym::Home,
            "end" => Sym::End,
            "pageup" => Sym::PageUp,
            "pagedown" => Sym::PageDown,
            "insert" => Sym::Insert,
            "delete" => Sym::Delete,
            "print" => Sym::Print,
            "super" => Sym::Super,
            "space" => Sym::Char(' '),
            k if k.len() > 1 && k.starts_with('f') => Sym::F(k[1..].parse().ok()?),
            k if k.chars().count() == 1 => Sym::Char(k.chars().next()?),
            _ => return None,
        };
        Some(Key { sym, mods, repeat: false })
    }

    /// The bytes an xterm sends for this key.
    pub fn bytes(&self, app_keys: bool) -> Vec<u8> {
        let m = 1 + (self.mods & SHIFT) + if self.mods & ALT != 0 { 2 } else { 0 } + if self.mods & CTRL != 0 { 4 } else { 0 };
        let arrow = |c: char| {
            if m > 1 { format!("\x1b[1;{}{}", m, c) } else if app_keys { format!("\x1bO{}", c) } else { format!("\x1b[{}", c) }
        };
        let tilde = |n: u8| if m > 1 { format!("\x1b[{};{}~", n, m) } else { format!("\x1b[{}~", n) };
        let alt = |s: String| if self.mods & ALT != 0 { format!("\x1b{}", s) } else { s };
        let s = match self.sym {
            Sym::Char(c) if self.mods & CTRL != 0 => {
                let b = match c.to_ascii_lowercase() {
                    'a'..='z' => c.to_ascii_lowercase() as u8 - b'a' + 1,
                    ' ' | '@' | '2' => 0,
                    '[' | '3' => 27,
                    '\\' | '4' => 28,
                    ']' | '5' => 29,
                    '^' | '6' => 30,
                    '_' | '-' | '/' | '7' => 31,
                    '8' | '?' => 127,
                    c => return alt(c.to_string()).into_bytes(),
                };
                alt((b as char).to_string())
            }
            Sym::Char(c) => alt(c.to_string()),
            Sym::Enter => alt("\r".into()),
            Sym::Backspace => alt(if self.mods & CTRL != 0 { "\x08" } else { "\x7f" }.into()),
            Sym::Tab if self.mods & SHIFT != 0 => "\x1b[Z".into(),
            Sym::Tab => alt("\t".into()),
            Sym::Esc => "\x1b".into(),
            Sym::Up => arrow('A'),
            Sym::Down => arrow('B'),
            Sym::Right => arrow('C'),
            Sym::Left => arrow('D'),
            Sym::Home => arrow('H'),
            Sym::End => arrow('F'),
            Sym::Insert => tilde(2),
            Sym::Delete => tilde(3),
            Sym::PageUp => tilde(5),
            Sym::PageDown => tilde(6),
            Sym::F(n @ 1..=4) => {
                let c = (b'P' + n - 1) as char;
                if m > 1 { format!("\x1b[1;{}{}", m, c) } else { format!("\x1bO{}", c) }
            }
            Sym::F(n @ 5..=12) => tilde([15, 17, 18, 19, 20, 21, 23, 24][n as usize - 5]),
            _ => String::new(),
        };
        s.into_bytes()
    }
}

/// The console's key table, read from the kernel.
#[derive(Clone)]
pub struct Keymap {
    /// Plain, Shift, AltGr, Shift+AltGr.
    table: [[u16; 128]; 4],
    /// (mark, letter, result)
    pairs: Vec<(char, char, char)>,
}

const KDGKBENT: u64 = 0x4B46;
const KDGKBDIACRUC: u64 = 0x4BFA;
const DEAD: &[u8] = b"`'^~\",_U.*=cki#o!?+-)(:n;$@";

const US: [(u16, &str, &str); 5] = [
    (2, "1234567890-=", "!@#$%^&*()_+"),
    (16, "qwertyuiop[]", "QWERTYUIOP{}"),
    (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
    (43, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
    (57, " ", " "),
];

impl Keymap {
    /// The American layout, where the kernel cannot be asked.
    pub fn us() -> Keymap {
        let mut table = [[0x0200u16; 128]; 4];
        for (from, plain, shifted) in US {
            for (t, s) in [plain, shifted, plain, shifted].iter().enumerate() {
                for (i, c) in s.chars().enumerate() {
                    table[t][from as usize + i] = c as u16 ^ 0xf000;
                }
            }
        }
        for t in &mut table {
            for (code, v) in [(42, 0x0700), (54, 0x0700), (29, 0x0702), (97, 0x0702), (56, 0x0703), (100, 0x0701), (58, 0x0207)] {
                t[code] = v;
            }
        }
        let mut pairs = vec![];
        for (d, from, to) in [('"', "aouAOUei", "äöüÄÖÜëï"), ('\'', "aeiouAE", "áéíóúÁÉ"), ('`', "aeiou", "àèìòù"), ('^', "aeiou", "âêîôû"), ('~', "ano", "ãñõ")] {
            pairs.extend(from.chars().zip(to.chars()).map(|(a, b)| (d, a, b)));
        }
        Keymap { table, pairs }
    }

    pub fn read(fd: RawFd) -> Keymap {
        let mut m = Keymap::us();
        let mut table = [[0u16; 128]; 4];
        for (t, row) in table.iter_mut().enumerate() {
            for (code, v) in row.iter_mut().enumerate() {
                let mut e = [t as u16 | (code as u16) << 8, 0];
                if cfg!(target_endian = "big") {
                    e[0] = (t as u16) << 8 | code as u16;
                }
                if sys::ioctl_ref(fd, KDGKBENT, &mut e).is_err() {
                    return m;
                }
                *v = e[1];
            }
        }
        // (a keyboard switched off only shows holes)
        if table[0][30] >> 8 == 2 {
            return m;
        }
        m.table = table;
        let mut d = [0u32; 1 + 256 * 3];
        if sys::ioctl_ref(fd, KDGKBDIACRUC, &mut d).is_ok() {
            let c = |v: u32| char::from_u32(v).unwrap_or(' ');
            m.pairs = d[1..].chunks(3).take(d[0].min(256) as usize).map(|p| (c(p[0]), c(p[1]), c(p[2]))).collect();
        }
        m
    }

    pub fn modifier(&self, code: u16) -> Option<Mods> {
        if code == 125 || code == 126 {
            return Some(SUPER);
        }
        let v = *self.table[0].get(code as usize)?;
        if v >> 8 != 7 {
            return None;
        }
        Some(match v & 255 {
            1 => ALTGR,
            2 | 6 | 7 => CTRL,
            3 => ALT,
            _ => SHIFT,
        })
    }

    pub fn is_caps(&self, code: u16) -> bool {
        self.table[0].get(code as usize).is_some_and(|v| *v == 0x0207)
    }

    pub fn compose(&self, mark: char, letter: char) -> Option<char> {
        self.pairs.iter().find(|p| p.0 == mark && p.1 == letter).map(|p| p.2)
    }

    pub fn sym(&self, code: u16, mods: Mods, caps: bool, num: bool) -> Sym {
        if let Some(e) = extra(code) {
            return Sym::Extra(e);
        }
        // Keys that are the same in every layout.
        match code {
            1 if self.table[0][1] >> 8 != 0 || self.table[0][1] == 0 => return Sym::Esc,
            59..=68 => return Sym::F(code as u8 - 58),
            87 => return Sym::F(11),
            88 => return Sym::F(12),
            99 | 210 => return Sym::Print,
            96 => return Sym::Enter,
            102 => return Sym::Home,
            103 => return Sym::Up,
            104 => return Sym::PageUp,
            105 => return Sym::Left,
            106 => return Sym::Right,
            107 => return Sym::End,
            108 => return Sym::Down,
            109 => return Sym::PageDown,
            110 => return Sym::Insert,
            111 => return Sym::Delete,
            113 => return Sym::Mute,
            114 => return Sym::VolumeDown,
            115 => return Sym::VolumeUp,
            55 => return Sym::Char('*'),
            74 => return Sym::Char('-'),
            78 => return Sym::Char('+'),
            98 => return Sym::Char('/'),
            71..=83 => {
                let i = code as usize - 71;
                return if num {
                    Sym::Char(b"789-456+1230."[i] as char)
                } else {
                    [
                        Sym::Home, Sym::Up, Sym::PageUp, Sym::None, Sym::Left, Sym::None, Sym::Right, Sym::None, Sym::End, Sym::Down, Sym::PageDown,
                        Sym::Insert, Sym::Delete,
                    ][i]
                };
            }
            _ => {}
        }
        let Some(&v) = self.table[(mods & (SHIFT | ALTGR)) as usize].get(code as usize) else { return Sym::None };
        let (kind, val) = (v >> 8, (v & 255) as u8);
        let c = match kind {
            0 | 11 => val as char,
            4 => return Sym::Dead(DEAD.get(val as usize).map_or('\'', |b| *b as char)),
            13 => return Sym::Dead(val as char),
            2 if val == 1 => return Sym::Enter,
            k if k >= 0xf0 || k > 14 => match char::from_u32((v ^ 0xf000) as u32) {
                Some(c) => c,
                None => return Sym::None,
            },
            _ => {
                return match code {
                    14 => Sym::Backspace,
                    15 => Sym::Tab,
                    28 => Sym::Enter,
                    _ => Sym::None,
                }
            }
        };
        match c {
            '\u{8}' | '\u{7f}' => Sym::Backspace,
            '\t' => Sym::Tab,
            '\r' | '\n' => Sym::Enter,
            '\u{1b}' => Sym::Esc,
            '\0' => Sym::None,
            c if caps && c.is_lowercase() => c.to_uppercase().next().map_or(Sym::None, Sym::Char),
            c if caps && c.is_uppercase() => c.to_lowercase().next().map_or(Sym::None, Sym::Char),
            c => Sym::Char(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_programs_get() {
        let b = |s: &str, app| String::from_utf8(Key::parse(s).unwrap().bytes(app)).unwrap();
        assert_eq!(b("a", false), "a");
        assert_eq!(b("ctrl+c", false), "\x03");
        assert_eq!(b("ctrl+space", false), "\0");
        assert_eq!(b("alt+x", false), "\x1bx");
        assert_eq!(b("up", false), "\x1b[A");
        assert_eq!(b("up", true), "\x1bOA");
        assert_eq!(b("shift+up", true), "\x1b[1;2A");
        assert_eq!(b("ctrl+right", true), "\x1b[1;5C");
        assert_eq!(b("f1", false), "\x1bOP");
        assert_eq!(b("f10", false), "\x1b[21~");
        assert_eq!(b("shift+tab", false), "\x1b[Z");
        assert_eq!(b("delete", false), "\x1b[3~");
        assert_eq!(b("+", false), "+");
    }

    #[test]
    fn the_mac_top_row() {
        // the kernel's numbers for the keys with pictures on them
        assert_eq!(extra(224), Some(Extra::Dimmer));
        assert_eq!(extra(225), Some(Extra::Brighter));
        assert_eq!(extra(229), Some(Extra::KeysDimmer));
        assert_eq!(extra(230), Some(Extra::KeysBrighter));
        assert_eq!(extra(120), Some(Extra::Windows));
        assert_eq!(extra(217), Some(Extra::Search));
        assert_eq!(extra(248), Some(Extra::Speak));
        assert_eq!(extra(142), Some(Extra::Quiet));
        assert_eq!(extra(165), Some(Extra::Before));
        assert_eq!(extra(164), Some(Extra::Play));
        assert_eq!(extra(163), Some(Extra::Next));
        // an ordinary letter is none of them
        assert_eq!(extra(30), None);
    }

    #[test]
    fn the_american_layout() {
        let k = Keymap::us();
        assert_eq!(k.sym(30, 0, false, true), Sym::Char('a'));
        assert_eq!(k.sym(30, SHIFT, true, true), Sym::Char('a'));
        assert_eq!(k.sym(44, SHIFT, false, true), Sym::Char('Z'));
        assert_eq!(k.sym(53, 0, false, true), Sym::Char('/'));
        assert_eq!(k.sym(57, 0, false, true), Sym::Char(' '));
        assert_eq!(k.sym(28, 0, false, true), Sym::Enter);
        assert_eq!(k.sym(14, 0, false, true), Sym::Backspace);
        assert_eq!(k.sym(15, 0, false, true), Sym::Tab);
        assert_eq!(k.sym(1, 0, false, true), Sym::Esc);
        assert_eq!(k.sym(79, 0, false, true), Sym::Char('1'));
        assert_eq!(k.sym(79, 0, false, false), Sym::End);
        assert_eq!(k.modifier(29), Some(CTRL));
        assert_eq!(k.modifier(125), Some(SUPER));
        assert_eq!(k.modifier(30), None);
        assert!(k.is_caps(58));
    }
}
