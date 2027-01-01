//! Install Megabyte: the live system copied onto the computer's disk, asked
//! with pictures, in English or German. The work is done by the installer the
//! text-mode system has too (kilobyte-install, through kb-root and only on the
//! live system): it says what can be chosen ("--plan") and takes the answers
//! ("--answers"), and writes how far it is to /run/kilobyte-install.progress.
//! Partitions for it are made and deleted by the partition manager's own
//! steps (apps/disks --root, through kb-root), with all of their checks.
use crate::edit::Field;
use crate::gfx::{mix, text_width, wrap, Canvas, Color, Rect};
use crate::keys::{Key, Sym};
use crate::look::Look;
use crate::natives::{button, meter, well, Ask, Mouse, Native};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

const KB_ROOT: &str = "/usr/lib/kilobyte/kb-root";
const PROGRESS: &str = "/run/kilobyte-install.progress";
const LOG: &str = "/var/log/kilobyte-install.log";
const STEPS: [&str; 5] = ["Welcome", "Where", "You", "Keyboard and time", "Install"];
const SIDE: i32 = 196;
const GB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;
/// The least Megabyte is installed into (kilobyte-install checks it, too).
const LEAST: u64 = 4 * GB;
const ROW: i32 = 26;

/// The keyboards of the installer (setup-questions.sh): layout and name.
pub const KEYBOARDS: [(&str, &str); 26] = [
    ("us", "English (US)"), ("gb", "English (UK)"), ("de", "German"), ("at", "German (Austria)"), ("ch", "Swiss"), ("fr", "French"),
    ("be", "Belgian"), ("es", "Spanish"), ("pt", "Portuguese"), ("br", "Portuguese (Brazil)"), ("it", "Italian"), ("nl", "Dutch"),
    ("dk", "Danish"), ("no", "Norwegian"), ("se", "Swedish"), ("fi", "Finnish"), ("pl", "Polish"), ("cz", "Czech"), ("hu", "Hungarian"),
    ("tr", "Turkish"), ("ru", "Russian"), ("ua", "Ukrainian"), ("gr", "Greek"), ("jp", "Japanese"), ("latam", "Spanish (Latin America)"),
    ("ca", "Canadian (French)"),
];
/// Their names in German, in the same order.
const KEYBOARDS_DE: [&str; 26] = [
    "Englisch (USA)", "Englisch (GB)", "Deutsch", "Deutsch (Österreich)", "Schweiz", "Französisch",
    "Belgisch", "Spanisch", "Portugiesisch", "Portugiesisch (Brasilien)", "Italienisch", "Niederländisch",
    "Dänisch", "Norwegisch", "Schwedisch", "Finnisch", "Polnisch", "Tschechisch", "Ungarisch",
    "Türkisch", "Russisch", "Ukrainisch", "Griechisch", "Japanisch", "Spanisch (Lateinamerika)",
    "Kanadisch (Französisch)",
];

/// Where it can go.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A whole disk, erased: device, bytes, what it is.
    Disk(String, u64, String),
    /// Next to Windows 9x: its drive, its disk, size, used, the least and the most for Megabyte.
    Windows(String, String, u64, u64, u64, u64),
    /// A Mac's free space: "FIRST:SECTORS", bytes.
    Space(String, u64),
    /// A partition chosen (or made) on the partition page.
    Parts,
}

/// A partition, as --plan says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub disk: String,
    pub dev: String,
    /// Where it starts and how big it is, in bytes.
    pub start: u64,
    pub bytes: u64,
    /// Its file system and name ("" for none).
    pub fs: String,
    pub label: String,
    /// "efi", "bios", "extended" or "".
    pub role: String,
    /// Why it must not be changed.
    pub why: Option<String>,
}

/// Free space on a disk: sectors for making a partition, bytes for showing it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gap {
    pub disk: String,
    pub first: u64,
    pub sectors: u64,
    pub start: u64,
    pub bytes: u64,
}

/// A line of a disk's map: a partition or free space.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    P(Part),
    G(Gap),
}
impl Row {
    fn start(&self) -> u64 {
        match self {
            Row::P(p) => p.start,
            Row::G(g) => g.start,
        }
    }
    fn bytes(&self) -> u64 {
        match self {
            Row::P(p) => p.bytes,
            Row::G(g) => g.bytes,
        }
    }
}

/// Megabyte can go into it: nothing protects it, it is no boot partition, and it is big enough.
fn usable(p: &Part) -> bool {
    p.why.is_none() && p.role.is_empty() && p.bytes >= LEAST
}

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub places: Vec<Place>,
    pub keymap: String,
    pub tz: String,
    pub host: String,
    /// Why it cannot be installed (not the live system, a Mac without room...).
    pub fail: Option<String>,
    /// The computer starts with UEFI (else with a BIOS).
    pub uefi: bool,
    /// Each disk's partition table: "gpt", "dos" or "" (none).
    pub tables: Vec<(String, String)>,
    pub parts: Vec<Part>,
    pub gaps: Vec<Gap>,
}

impl Plan {
    /// The disks that can be installed on: device, bytes, what it is.
    fn disks(&self) -> Vec<(String, u64, String)> {
        self.places.iter().filter_map(|p| if let Place::Disk(d, b, w) = p { Some((d.clone(), *b, w.clone())) } else { None }).collect()
    }
    /// A disk's partitions and free space, in their order on it.
    fn rows(&self, disk: &str) -> Vec<Row> {
        let mut v: Vec<Row> = self.parts.iter().filter(|p| p.disk == disk && p.role != "extended").cloned().map(Row::P).collect();
        v.extend(self.gaps.iter().filter(|g| g.disk == disk).cloned().map(Row::G));
        v.sort_by_key(|r| r.start());
        v
    }
    fn table(&self, disk: &str) -> &str {
        self.tables.iter().find(|t| t.0 == disk).map_or("", |t| t.1.as_str())
    }
    /// What a disk needs before it can start Megabyte from a partition: a
    /// boot partition (EFI) with UEFI, a BIOS boot partition on GPT with a BIOS.
    fn boot_needed(&self, disk: &str) -> Option<&'static str> {
        let has = |role: &str| self.parts.iter().any(|p| p.disk == disk && p.role == role);
        if self.uefi {
            (!has("efi")).then_some("efi")
        } else {
            (self.table(disk) == "gpt" && !has("bios")).then_some("bios")
        }
    }
    fn part(&self, dev: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.dev == dev)
    }
}

/// What `kilobyte-install --plan` says.
pub fn parse_plan(text: &str) -> Plan {
    let mut p = Plan::default();
    for l in text.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let word = |i: usize| f.get(i).map(|v| if *v == "-" { "" } else { *v }).unwrap_or("").to_string();
        match f[0] {
            "keymap" => p.keymap = word(1),
            "tz" => p.tz = word(1),
            "host" => p.host = word(1),
            "disk" if f.len() >= 5 => {
                let what = format!("{} {}", word(3), f[4]).trim().to_string();
                p.places.push(Place::Disk(f[1].into(), n(2), what));
            }
            "windows" if f.len() >= 7 => p.places.insert(0, Place::Windows(f[1].into(), f[2].into(), n(3), n(4), n(5), n(6))),
            "space" if f.len() >= 3 => p.places.push(Place::Space(f[1].into(), n(2))),
            "fail" => p.fail = Some(word(1)),
            "firmware" => p.uefi = word(1) == "uefi",
            "table" if f.len() >= 3 => p.tables.push((f[1].into(), word(2))),
            "part" if f.len() >= 9 => p.parts.push(Part {
                disk: f[1].into(),
                dev: f[2].into(),
                start: n(3),
                bytes: n(4),
                fs: word(5),
                label: word(6),
                role: word(7),
                why: Some(word(8)).filter(|w| !w.is_empty()),
            }),
            "free" if f.len() >= 6 => p.gaps.push(Gap { disk: f[1].into(), first: n(2), sectors: n(3), start: n(4), bytes: n(5) }),
            _ => {}
        }
    }
    // (into a partition: on a PC whose disks the installer could look into)
    if !p.tables.is_empty() && !p.places.iter().any(|x| matches!(x, Place::Space(..))) && p.places.iter().any(|x| matches!(x, Place::Disk(..))) {
        p.places.push(Place::Parts);
    }
    if p.fail.is_none() && p.places.is_empty() && !text.is_empty() {
        p.fail = Some("There is no disk to install on: Megabyte needs at least 4 GB that are not the stick it runs from.".into());
    }
    p
}

pub fn size_text(b: u64) -> String {
    if b >= 100 * GB {
        format!("{} GB", b / GB)
    } else if b >= GB {
        format!("{:.1} GB", b as f64 / GB as f64)
    } else {
        format!("{} MB", (b + MIB / 2) / MIB)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field4 {
    User,
    Pass,
    Again,
    Host,
}

enum Work {
    Asking(Receiver<String>),
    /// The installer runs: since when, and what it said at the end.
    Running(Instant, Receiver<String>),
    /// A partition is made or deleted: whether it went, what was said, the plan after it.
    #[cfg_attr(test, allow(dead_code))]
    Changing(Receiver<(bool, String, String)>),
}

pub struct Setup {
    step: usize,
    plan: Option<Plan>,
    place: usize,
    /// Next to Windows: how much for Megabyte.
    room: u64,
    /// In German.
    de: bool,
    /// On the partition page (step 1, "In a partition").
    parts_page: bool,
    /// The disk shown there, the line chosen on it, and the partition for Megabyte.
    pdisk: usize,
    prow: usize,
    chosen: Option<String>,
    /// How big a new partition gets.
    new_size: u64,
    /// "Delete" was pressed once: pressed again, it deletes.
    sure: bool,
    /// What the last change said, and what it will say when it goes.
    note: String,
    will_say: String,
    /// The line to choose when the disk has changed (where it starts).
    then_choose: Option<u64>,
    /// (the tests: what would have been run)
    #[cfg(test)]
    ran: Vec<Vec<String>>,
    user: Field,
    pass: Field,
    again: Field,
    host: Field,
    auto: bool,
    focus: Field4,
    keymap: usize,
    tz: String,
    tz_find: Field,
    zones: Vec<String>,
    tz_top: usize,
    said: String,
    work: Option<Work>,
    progress: (i32, String),
    done: Option<Result<(), String>>,
    asks: Vec<Ask>,
    spots: Vec<(Rect, String)>,
    /// Where its inside was drawn last.
    origin: (i32, i32),
}

fn ask_plan() -> String {
    let out = Command::new("sudo").args(["-n", KB_ROOT, "install", "plan"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

impl Setup {
    pub fn new() -> Setup {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let text = ask_plan();
            let _ = tx.send(if text.trim().is_empty() { "fail\tStart the computer from the Megabyte USB stick or DVD to install it.".into() } else { text });
        });
        let mut s = Setup::empty();
        s.work = Some(Work::Asking(rx));
        s
    }
    fn empty() -> Setup {
        Setup {
            step: 0,
            plan: None,
            place: 0,
            room: 0,
            de: crate::words::german(),
            parts_page: false,
            pdisk: 0,
            prow: 0,
            chosen: None,
            new_size: 0,
            sure: false,
            note: String::new(),
            will_say: String::new(),
            then_choose: None,
            #[cfg(test)]
            ran: vec![],
            user: Field::default(),
            pass: Field { hidden: true, ..Field::default() },
            again: Field { hidden: true, ..Field::default() },
            host: Field::new("megabyte"),
            auto: false,
            focus: Field4::User,
            keymap: 0,
            tz: "UTC".into(),
            tz_find: Field::default(),
            zones: zones(),
            tz_top: 0,
            said: String::new(),
            work: None,
            progress: (0, String::new()),
            done: None,
            asks: vec![],
            spots: vec![],
            origin: (0, 0),
        }
    }
    /// With a plan that is known already (the tests), in English.
    #[cfg(test)]
    pub fn with_plan(text: &str) -> Setup {
        let mut s = Setup::empty();
        s.take_plan(parse_plan(text));
        s.de = false;
        s
    }
    fn take_plan(&mut self, p: Plan) {
        self.keymap = KEYBOARDS.iter().position(|k| k.0 == p.keymap).unwrap_or(0);
        // (a German keyboard: most likely German words, too; the first page can change it)
        if matches!(p.keymap.as_str(), "de" | "at") {
            self.de = true;
        }
        if !p.tz.is_empty() {
            self.tz = p.tz.clone();
        }
        self.tz_top = self.zones.iter().position(|z| *z == self.tz).unwrap_or(0).saturating_sub(3);
        if !p.host.is_empty() {
            self.host = Field::new(&p.host);
            self.host.all = false;
        }
        if let Some(Place::Windows(_, _, _, _, least, most)) = p.places.first() {
            self.room = (16 * GB).clamp(*least, *most);
        }
        self.plan = Some(p);
    }

    // ----- words -----

    /// In the chosen language.
    fn t(&self, en: &str) -> String {
        if self.de {
            german(en).unwrap_or(en).to_string()
        } else {
            en.to_string()
        }
    }
    /// In the chosen language, with each "{}" filled in.
    fn tf(&self, en: &str, a: &[&str]) -> String {
        fill(&self.t(en), a)
    }
    /// What the installer and the partition manager say.
    fn back_end(&self, s: &str) -> String {
        let s = megabyte_words(s);
        if self.de {
            back_end_de(&s)
        } else {
            s
        }
    }
    fn bytes_text(&self, b: u64) -> String {
        let s = size_text(b);
        if self.de {
            s.replace('.', ",")
        } else {
            s
        }
    }
    fn keyboard(&self, i: usize) -> &'static str {
        if self.de {
            KEYBOARDS_DE[i]
        } else {
            KEYBOARDS[i].1
        }
    }

    fn place(&self) -> Option<&Place> {
        self.plan.as_ref()?.places.get(self.place)
    }

    // ----- the partition page -----

    fn pdisk_name(&self) -> String {
        self.plan.as_ref().and_then(|p| p.disks().get(self.pdisk).map(|d| d.0.clone())).unwrap_or_default()
    }
    fn prows(&self) -> Vec<Row> {
        self.plan.as_ref().map(|p| p.rows(&self.pdisk_name())).unwrap_or_default()
    }
    /// Chooses a line of the disk's map: a partition Megabyte can go into is
    /// then the one; free space gets all of itself for a new partition.
    fn choose_row(&mut self, i: usize) {
        let rows = self.prows();
        self.prow = i.min(rows.len().saturating_sub(1));
        self.sure = false;
        match rows.get(self.prow) {
            Some(Row::P(p)) if usable(p) => self.chosen = Some(p.dev.clone()),
            Some(Row::G(g)) => self.new_size = g.bytes,
            _ => {}
        }
        self.said.clear();
    }
    fn choose_disk(&mut self, i: usize) {
        self.pdisk = i;
        self.prow = 0;
        self.sure = false;
        self.note.clear();
        // (the partition for Megabyte, if that disk has it)
        let rows = self.prows();
        if let Some(at) = rows.iter().position(|r| matches!(r, Row::P(p) if Some(&p.dev) == self.chosen.as_ref())) {
            self.prow = at;
        } else if let Some(at) = rows.iter().position(|r| matches!(r, Row::G(_))) {
            self.choose_row(at);
        }
    }

    /// One step of the partition manager, as root, then the disks again.
    fn change(&mut self, args: Vec<String>, will_say: String, then_choose: Option<u64>) {
        self.will_say = will_say;
        self.then_choose = then_choose;
        self.sure = false;
        self.note = self.t("Working…");
        #[cfg(test)]
        {
            self.ran.push(args);
        }
        #[cfg(not(test))]
        {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let out = Command::new("sudo").args(["-n", KB_ROOT, "install"]).args(&args).stdin(Stdio::null()).output();
                let (ok, said) = match out {
                    Ok(o) => {
                        let err = String::from_utf8_lossy(&o.stderr).lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("").to_string();
                        (o.status.success(), err)
                    }
                    Err(e) => (false, e.to_string()),
                };
                let _ = tx.send((ok, said, ask_plan()));
            });
            self.work = Some(Work::Changing(rx));
        }
    }
    /// The disks after a change.
    fn changed(&mut self, ok: bool, said: &str, plan: &str) {
        let disk = self.pdisk_name();
        let new = parse_plan(plan);
        if new.fail.is_none() && !new.places.is_empty() {
            self.place = new.places.iter().position(|p| *p == Place::Parts).unwrap_or(0);
            self.pdisk = new.disks().iter().position(|d| d.0 == disk).unwrap_or(0);
            if let Some(c) = self.chosen.clone() {
                if !new.part(&c).is_some_and(usable) {
                    self.chosen = None;
                }
            }
            self.plan = Some(new);
        }
        let rows = self.prows();
        let at = self.then_choose.take().and_then(|s| rows.iter().position(|r| r.start() == s));
        match at {
            Some(i) if ok => self.choose_row(i),
            _ => self.prow = self.prow.min(rows.len().saturating_sub(1)),
        }
        self.note = if ok {
            std::mem::take(&mut self.will_say)
        } else if said.is_empty() {
            self.t("That did not work.")
        } else {
            self.back_end(said)
        };
    }

    /// Presses one of the partition page's buttons.
    fn part_button(&mut self, id: &str) {
        let disk = self.pdisk_name();
        let rows = self.prows();
        match (id, rows.get(self.prow)) {
            ("table", _) => self.change(vec!["table".into(), disk], self.t("The disk has a partition table now."), None),
            ("make", Some(Row::G(g))) => {
                let ss = (g.bytes / g.sectors.max(1)).max(1);
                let step = (MIB / ss).max(1);
                let n = if self.new_size >= g.bytes { g.sectors } else { (self.new_size / ss) / step * step };
                let will = self.tf("A partition of {} was made.", &[&self.bytes_text(n * ss)]);
                self.change(vec!["create".into(), disk, g.first.to_string(), n.to_string(), "ext4".into(), "megabyte".into()], will, Some(g.start));
            }
            ("boot", Some(Row::G(g))) => {
                let ss = (g.bytes / g.sectors.max(1)).max(1);
                let need = self.plan.as_ref().and_then(|p| p.boot_needed(&disk)).unwrap_or("efi");
                let (bytes, fs) = if need == "bios" { (MIB, "bios") } else { (512 * MIB, "efi") };
                let n = (bytes / ss).min(g.sectors);
                let will = self.t("The boot partition was made.");
                self.change(vec!["create".into(), disk, g.first.to_string(), n.to_string(), fs.into(), if fs == "efi" { "EFI".into() } else { "bios".into() }], will, None);
                // (what is left of the space is chosen next)
                self.then_choose = Some(g.start + n * ss);
            }
            ("delete", Some(Row::P(p))) => {
                if !self.sure {
                    self.sure = true;
                    return;
                }
                let will = self.tf("{} was deleted.", &[p.dev.trim_start_matches("/dev/")]);
                if self.chosen.as_ref() == Some(&p.dev) {
                    self.chosen = None;
                }
                self.change(vec!["erase".into(), p.dev.clone()], will, Some(p.start));
            }
            _ => {}
        }
    }

    // ----- the pages -----

    /// What is wrong on this page, if anything.
    fn check(&self) -> Option<String> {
        match self.step {
            1 if self.parts_page => {
                let plan = self.plan.as_ref()?;
                let Some(c) = self.chosen.as_ref().and_then(|c| plan.part(c)) else {
                    return Some(self.t("Choose a partition for Megabyte, or make one in free space."));
                };
                match plan.boot_needed(&c.disk) {
                    Some("efi") => Some(self.t("This disk needs a boot partition (EFI) of 512 MB first: make it in free space.")),
                    Some(_) => Some(self.t("This disk needs a BIOS boot partition of 1 MB first: make it in free space.")),
                    None => None,
                }
            }
            1 => self.place().is_none().then(|| self.t("Choose where Megabyte goes.")),
            2 => {
                let (u, p, h) = (self.user.get(), self.pass.get(), self.host.get());
                let ok_user = u.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && u.len() <= 32 && u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
                let ok_host = !h.is_empty() && h.len() <= 63 && !h.starts_with('-') && !h.ends_with('-') && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
                if !ok_user {
                    Some(self.t("Your user name: lower case letters and digits, a letter first (such as \"ada\")."))
                } else if ["root", "daemon", "bin", "sys", "user", "nobody", "messagebus"].contains(&u.as_str()) {
                    Some(self.tf("\"{}\" belongs to the system. Choose another name.", &[&u]))
                } else if p.is_empty() {
                    Some(self.t("Choose a password."))
                } else if p != self.again.get() {
                    Some(self.t("The two passwords are not the same."))
                } else if !ok_host {
                    Some(self.t("The computer's name: letters, digits and dashes."))
                } else {
                    None
                }
            }
            3 => (!self.zones.is_empty() && !self.zones.contains(&self.tz) && self.tz != "UTC").then(|| self.t("Choose a time zone.")),
            _ => None,
        }
    }

    /// The answers for kilobyte-install --answers.
    pub fn answers(&self) -> String {
        let mut v = vec![];
        match self.place() {
            Some(Place::Disk(d, ..)) => v.extend([("MODE", "disk".to_string()), ("DISK", d.clone())]),
            Some(Place::Windows(..)) => v.extend([("MODE", "alongside".to_string()), ("KB_SIZE", self.room.to_string())]),
            Some(Place::Space(s, _)) => v.extend([("MODE", "apple".to_string()), ("APPLE_SPACE", s.clone())]),
            Some(Place::Parts) => v.extend([("MODE", "part".to_string()), ("PART", self.chosen.clone().unwrap_or_default())]),
            None => {}
        }
        v.extend([
            ("KEYMAP", KEYBOARDS[self.keymap].0.to_string()),
            ("TZONE", self.tz.clone()),
            ("HOST", self.host.get()),
            ("NAME", self.user.get()),
            ("PW1", self.pass.get().replace('\n', "")),
            ("AUTOLOGIN", if self.auto { "yes" } else { "no" }.to_string()),
            ("SETUP_LANGUAGE", if self.de { "de" } else { "en" }.to_string()),
        ]);
        v.iter().map(|(k, x)| format!("{}={}\n", k, x)).collect()
    }

    fn next(&mut self) {
        if matches!(self.work, Some(Work::Changing(_))) {
            return;
        }
        if let Some(why) = self.check() {
            self.said = why;
            return;
        }
        self.said.clear();
        if self.step == 1 && !self.parts_page && self.place() == Some(&Place::Parts) {
            // (first the partitions)
            self.parts_page = true;
            let d = self.pdisk;
            self.choose_disk(d);
            return;
        }
        if self.step == 4 {
            return self.install();
        }
        self.step += 1;
    }
    fn back(&mut self) {
        if matches!(self.work, Some(Work::Changing(_))) {
            return;
        }
        if self.step == 1 && self.parts_page {
            self.parts_page = false;
            self.said.clear();
            return;
        }
        if self.step > 0 && self.step < 5 {
            self.step -= 1;
            self.said.clear();
        }
    }

    fn install(&mut self) {
        let answers = self.answers();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let child = Command::new("sudo").args(["-n", KB_ROOT, "install", "answers"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            let said = match child {
                Ok(mut c) => {
                    if let Some(mut i) = c.stdin.take() {
                        let _ = i.write_all(answers.as_bytes());
                    }
                    c.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
                }
                Err(e) => format!("fail\t{}", e),
            };
            let _ = tx.send(said);
        });
        let _ = std::fs::remove_file(PROGRESS);
        self.progress = (0, self.t("Starting…"));
        self.work = Some(Work::Running(Instant::now(), rx));
        self.step = 5;
    }

    /// What the installer says at the end.
    fn finished(&mut self, said: &str) {
        let last = said.lines().rev().find(|l| l.starts_with("ok") || l.starts_with("fail")).unwrap_or("fail\tit ended without a word");
        self.done = Some(match last.split_once('\t') {
            Some(("ok", _)) => Ok(()),
            Some((_, why)) => Err(megabyte_words(why)),
            None => Err("it ended without a word".into()),
        });
        self.step = 6;
    }

    fn field(&mut self, f: Field4) -> &mut Field {
        match f {
            Field4::User => &mut self.user,
            Field4::Pass => &mut self.pass,
            Field4::Again => &mut self.again,
            Field4::Host => &mut self.host,
        }
    }
    fn shown_zones(&self) -> Vec<&String> {
        let q = self.tz_find.get().to_lowercase().replace(' ', "_");
        self.zones.iter().filter(|z| q.is_empty() || z.to_lowercase().contains(&q)).collect()
    }

    /// A partition's colour on the disk's map.
    fn part_color(p: &Part, l: &Look) -> Color {
        match (p.role.as_str(), p.fs.as_str()) {
            ("efi", _) | ("bios", _) | (_, "vfat") => mix(l.panel, 0xd9a441, 200),
            (_, "ext4") | (_, "ext3") | (_, "ext2") | (_, "btrfs") | (_, "xfs") => mix(l.panel, 0x3fa56b, 200),
            (_, "ntfs") | (_, "exfat") => mix(l.panel, 0x4a7fd6, 200),
            (_, "swap") => mix(l.panel, 0x9a7bd0, 200),
            _ => mix(l.panel, l.dim, 150),
        }
    }
    /// What a line of the map says about itself.
    fn row_words(&self, r: &Row) -> (String, String, bool) {
        match r {
            Row::G(_) => (self.t("Free space"), String::new(), false),
            Row::P(p) => {
                let name = p.dev.trim_start_matches("/dev/").to_string();
                let what = match p.role.as_str() {
                    "efi" => self.t("boot partition (EFI)"),
                    "bios" => self.t("BIOS boot partition"),
                    _ => {
                        let mut w = if p.fs.is_empty() { self.t("no file system") } else { p.fs.clone() };
                        if !p.label.is_empty() {
                            w = format!("{} · {}", w, p.label);
                        }
                        if let Some(why) = &p.why {
                            w = format!("{}, {}", w, self.tf("in use: {}", &[&self.back_end(why)]));
                        } else if p.bytes < LEAST {
                            w = format!("{}, {}", w, self.t("too small for Megabyte"));
                        }
                        w
                    }
                };
                if self.chosen.as_ref() == Some(&p.dev) {
                    // (what is there now, and that it goes)
                    return (name, if p.fs.is_empty() { self.t("Megabyte goes here") } else { self.tf("{}: erased for Megabyte", &[&what]) }, true);
                }
                (name, what, false)
            }
        }
    }

    fn draw_parts(&mut self, c: &mut Canvas, p: Rect, y: i32, l: &Look) {
        let Some(plan) = self.plan.as_ref() else { return };
        let disks = plan.disks();
        let mut y = y;
        // the disks
        if disks.len() > 1 {
            let mut x = p.x;
            for (i, (d, b, _)) in disks.iter().enumerate() {
                let t = format!("{}  {}", d.trim_start_matches("/dev/"), self.bytes_text(*b));
                let q = Rect::new(x, y, text_width(&t) + 24, 24);
                let on = i == self.pdisk;
                c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
                if !on {
                    c.chip_in(q, 1, l.panel);
                }
                c.text_center(q, &t, if on { l.on_accent } else { l.text });
                self.spots.push((q, format!("pdisk:{}", i)));
                x = q.right() + 8;
            }
            y += 34;
        }
        let Some((disk, total, _)) = disks.get(self.pdisk).cloned() else { return };
        if plan.table(&disk).is_empty() {
            c.text_fit(p.x, y + 4, p.w, &self.t("This disk has no partition table yet."), l.text);
            let b = Rect::new(p.x, y + 30, text_width(&self.t("Make a partition table")) + 40, 32);
            button(c, b, &self.t("Make a partition table"), l, true);
            self.spots.push((b, "pb:table".into()));
            self.draw_note(c, p, b.bottom() + 14, l);
            return;
        }
        let rows = plan.rows(&disk);
        let boot_needed = plan.boot_needed(&disk);
        // the map: each partition as wide as it is big (at least a few pixels)
        let bar = Rect::new(p.x, y, p.w, 30);
        well(c, bar, l);
        let inside = bar.inset(3);
        for (i, r) in rows.iter().enumerate() {
            let x0 = inside.x + (r.start() as u128 * inside.w as u128 / total.max(1) as u128) as i32;
            let x1 = (inside.x + ((r.start() + r.bytes()) as u128 * inside.w as u128 / total.max(1) as u128) as i32).max(x0 + 3).min(inside.right());
            let q = Rect::new(x0, inside.y, (x1 - x0 - 1).max(2), inside.h);
            match r {
                Row::P(part) => {
                    let col = if self.chosen.as_ref() == Some(&part.dev) { l.accent } else { Self::part_color(part, l) };
                    c.fill(q, col);
                }
                Row::G(_) => c.dither(q, mix(l.well, l.dim, 150), 6),
            }
            if i == self.prow {
                c.frame(q.inset(-1).and(inside), 2, l.text);
            }
            self.spots.push((q, format!("prow:{}", i)));
        }
        y = bar.bottom() + 8;
        // the list
        let free_h = p.bottom() - y - 96;
        let shown = ((free_h - 8) / ROW).clamp(2, 7) as usize;
        let list = Rect::new(p.x, y, p.w, shown as i32 * ROW + 8);
        well(c, list, l);
        let top = (self.prow + 1).saturating_sub(shown).min(rows.len().saturating_sub(shown));
        for (i, r) in rows.iter().enumerate().skip(top).take(shown) {
            let q = Rect::new(list.x + 4, list.y + 4 + (i - top) as i32 * ROW, list.w - 8, ROW - 2);
            let on = i == self.prow;
            if on {
                c.chip(q, mix(l.well, l.accent, 70));
            }
            let sw = Rect::new(q.x + 8, q.y + 6, 12, 12);
            match r {
                Row::P(part) => c.fill(sw, if self.chosen.as_ref() == Some(&part.dev) { l.accent } else { Self::part_color(part, l) }),
                Row::G(_) => {
                    c.frame(sw, 1, mix(l.well, l.dim, 150));
                    c.dither(sw.inset(1), mix(l.well, l.dim, 150), 6);
                }
            }
            let (name, what, mine) = self.row_words(r);
            c.text_fit(q.x + 28, q.y + 5, 100, &name, l.text);
            let sz = self.bytes_text(r.bytes());
            c.text(q.x + 190 - text_width(&sz), q.y + 5, &sz, l.text);
            c.text_fit(q.x + 206, q.y + 5, q.w - 212, &what, if mine { mix(l.text, l.accent, 200) } else { l.dim });
            self.spots.push((q, format!("prow:{}", i)));
        }
        y = list.bottom() + 10;
        // what can be done with the line chosen
        match rows.get(self.prow) {
            Some(Row::G(g)) => {
                if g.bytes >= LEAST {
                    let least = LEAST;
                    let steps = ((g.bytes - least) / (256 * MIB)).max(1) as i32;
                    let at = ((self.new_size.clamp(least, g.bytes) - least) / (256 * MIB)) as i32;
                    let m = Rect::new(p.x, y, p.w - 200, 22);
                    meter(c, m, at, steps, l);
                    self.spots.push((m, "newsize".into()));
                    c.text_fit(m.right() + 12, y + 4, 188, &self.tf("New partition: {}", &[&self.bytes_text(self.new_size.min(g.bytes))]), l.text);
                    y += 30;
                } else {
                    c.text_fit(p.x, y + 4, p.w, &format!("{} {}", self.tf("Free space: {}", &[&self.bytes_text(g.bytes)]), self.t("Megabyte needs at least 4 GB.")), l.dim);
                    y += 26;
                }
                let mut x = p.x;
                if g.bytes >= LEAST {
                    let t = self.t("Make a partition");
                    let b = Rect::new(x, y, text_width(&t) + 36, 30);
                    button(c, b, &t, l, boot_needed.is_none());
                    self.spots.push((b, "pb:make".into()));
                    x = b.right() + 10;
                }
                if boot_needed.is_some() {
                    let t = self.t("Make a boot partition");
                    let b = Rect::new(x, y, text_width(&t) + 36, 30);
                    button(c, b, &t, l, true);
                    self.spots.push((b, "pb:boot".into()));
                }
                y += 36;
            }
            Some(Row::P(part)) => {
                let hint = if self.sure {
                    self.tf("Everything on {} is lost for good.", &[part.dev.trim_start_matches("/dev/")])
                } else if usable(part) {
                    self.tf("Megabyte goes here. Everything on {} is erased.", &[part.dev.trim_start_matches("/dev/")])
                } else if part.why.is_none() && part.role.is_empty() {
                    self.t("Megabyte needs at least 4 GB.")
                } else {
                    String::new()
                };
                c.text_fit(p.x, y + 4, p.w, &hint, if self.sure { mix(l.text, 0xe0455a, 170) } else { l.dim });
                y += 26;
                if part.why.is_none() {
                    let t = if self.sure { self.t("Really delete?") } else { self.t("Delete") };
                    let b = Rect::new(p.x, y, text_width(&t) + 36, 30);
                    button(c, b, &t, l, self.sure);
                    self.spots.push((b, "pb:delete".into()));
                }
                y += 36;
            }
            None => {}
        }
        if let Some(need) = boot_needed {
            if self.note.is_empty() {
                let t = if need == "efi" { "This disk needs a boot partition (EFI) of 512 MB first: make it in free space." } else { "This disk needs a BIOS boot partition of 1 MB first: make it in free space." };
                self.note = self.t(t);
            }
        }
        self.draw_note(c, p, y, l);
    }
    fn draw_note(&self, c: &mut Canvas, p: Rect, y: i32, l: &Look) {
        for (i, line) in wrap(&self.note, p.w).iter().take(2).enumerate() {
            c.text(p.x, y + i as i32 * 18, line, l.dim);
        }
    }
}

/// The installer's words are those of Kilobyte.
fn megabyte_words(s: &str) -> String {
    s.replace("Kilobyte", "Megabyte")
}

/// Each "{}" of `t` filled with the next of `a`.
fn fill(t: &str, a: &[&str]) -> String {
    let mut out = String::new();
    let mut parts = t.split("{}");
    out.push_str(parts.next().unwrap_or(""));
    for (i, rest) in parts.enumerate() {
        out.push_str(a.get(i).copied().unwrap_or(""));
        out.push_str(rest);
    }
    out
}

/// `s` as the pattern `pat` (with "{}" for anything): what each "{}" is.
fn matches_pattern(pat: &str, s: &str) -> Option<Vec<String>> {
    let lits: Vec<&str> = pat.split("{}").collect();
    let mut rest = s.strip_prefix(lits[0])?;
    if lits.len() == 1 {
        return rest.is_empty().then(Vec::new);
    }
    let mut got = vec![];
    for (i, lit) in lits.iter().enumerate().skip(1) {
        let at = if i == lits.len() - 1 { rest.strip_suffix(lit)?.len() } else { rest.find(lit)? };
        got.push(rest[..at].to_string());
        rest = &rest[at + lit.len()..];
    }
    Some(got)
}

/// What the back end says, in German where it is known (the rest as it is).
fn back_end_de(s: &str) -> String {
    for (en, de) in BACK_END_DE {
        if let Some(got) = matches_pattern(en, s) {
            let got: Vec<String> = got.iter().map(|g| back_end_de(g)).collect();
            let refs: Vec<&str> = got.iter().map(|g| g.as_str()).collect();
            return fill(de, &refs);
        }
    }
    s.to_string()
}

/// The pages' words in German.
fn german(en: &str) -> Option<&'static str> {
    WORDS_DE.iter().find(|(e, _)| *e == en).map(|(_, d)| *d)
}

const WORDS_DE: &[(&str, &str)] = &[
    ("Welcome", "Willkommen"),
    ("Where", "Wohin"),
    ("You", "Ihr Konto"),
    ("Keyboard and time", "Tastatur und Zeit"),
    ("Install", "Installieren"),
    ("Setup", "Installation"),
    ("Install Megabyte", "Megabyte installieren"),
    ("One moment…", "Einen Moment …"),
    ("Megabyte looks at this computer's disks.", "Megabyte sieht sich die Festplatten dieses Computers an."),
    ("Megabyte cannot be installed here", "Megabyte kann hier nicht installiert werden"),
    ("Close", "Schließen"),
    ("Setup copies Megabyte from this stick onto the computer's disk. It asks a few questions first; nothing is changed until you press Install.", "Die Installation kopiert Megabyte von diesem Stick auf die Festplatte des Computers. Vorher stellt sie ein paar Fragen; geändert wird erst etwas, wenn Sie auf „Installieren“ drücken."),
    ("It takes a few minutes.", "Das dauert ein paar Minuten."),
    ("What you set up here (Wi-Fi, keyboard, colours) comes along.", "Was Sie hier eingerichtet haben (WLAN, Tastatur, Farben), kommt mit."),
    ("Afterwards the computer starts Megabyte by itself, without the stick.", "Danach startet der Computer Megabyte von selbst, ohne den Stick."),
    ("Where should Megabyte go?", "Wohin soll Megabyte?"),
    ("The whole disk {}", "Die ganze Festplatte {}"),
    ("{}, {}: everything on it is erased", "{}, {}: alles darauf wird gelöscht"),
    ("Next to Windows", "Neben Windows"),
    ("{} is {} ({} used); at every start you choose", "{} hat {} ({} belegt); bei jedem Start wählen Sie"),
    ("Free space next to macOS", "Freier Platz neben macOS"),
    ("{}; macOS and its files stay as they are", "{}; macOS und seine Dateien bleiben, wie sie sind"),
    ("In a partition", "In eine Partition"),
    ("Make partitions in free space, or choose one; the others stay", "Partitionen im freien Platz anlegen oder eine wählen; die anderen bleiben"),
    ("{} for Megabyte, {} stay for Windows", "{} für Megabyte, {} bleiben für Windows"),
    ("Partitions", "Partitionen"),
    ("Choose a partition for Megabyte, or make one in free space. The others stay as they are.", "Wählen Sie eine Partition für Megabyte oder legen Sie eine im freien Platz an. Die anderen bleiben, wie sie sind."),
    ("Free space", "Freier Platz"),
    ("Megabyte goes here", "Hier kommt Megabyte hin"),
    ("{}: erased for Megabyte", "{}: wird für Megabyte gelöscht"),
    ("boot partition (EFI)", "Boot-Partition (EFI)"),
    ("BIOS boot partition", "BIOS-Boot-Partition"),
    ("no file system", "kein Dateisystem"),
    ("too small for Megabyte", "zu klein für Megabyte"),
    ("in use: {}", "in Verwendung: {}"),
    ("This disk has no partition table yet.", "Diese Festplatte hat noch keine Partitionstabelle."),
    ("Make a partition table", "Partitionstabelle anlegen"),
    ("Free space: {}", "Freier Platz: {}"),
    ("New partition: {}", "Neue Partition: {}"),
    ("Make a partition", "Partition anlegen"),
    ("Make a boot partition", "Boot-Partition anlegen"),
    ("This disk needs a boot partition (EFI) of 512 MB first: make it in free space.", "Diese Festplatte braucht zuerst eine Boot-Partition (EFI) mit 512 MB: Legen Sie sie im freien Platz an."),
    ("This disk needs a BIOS boot partition of 1 MB first: make it in free space.", "Diese Festplatte braucht zuerst eine BIOS-Boot-Partition mit 1 MB: Legen Sie sie im freien Platz an."),
    ("Megabyte goes here. Everything on {} is erased.", "Hier kommt Megabyte hin. Alles auf {} wird gelöscht."),
    ("Megabyte needs at least 4 GB.", "Megabyte braucht mindestens 4 GB."),
    ("Delete", "Löschen"),
    ("Really delete?", "Wirklich löschen?"),
    ("Everything on {} is lost for good.", "Alles auf {} geht endgültig verloren."),
    ("Working…", "Einen Moment …"),
    ("That did not work.", "Das hat nicht geklappt."),
    ("A partition of {} was made.", "Eine Partition mit {} wurde angelegt."),
    ("The boot partition was made.", "Die Boot-Partition wurde angelegt."),
    ("{} was deleted.", "{} wurde gelöscht."),
    ("The disk has a partition table now.", "Die Festplatte hat jetzt eine Partitionstabelle."),
    ("Choose a partition for Megabyte, or make one in free space.", "Wählen Sie eine Partition für Megabyte oder legen Sie eine im freien Platz an."),
    ("Choose where Megabyte goes.", "Wählen Sie, wohin Megabyte kommt."),
    ("Your account on this computer. You are its administrator.", "Ihr Konto auf diesem Computer. Sie sind sein Administrator."),
    ("User name", "Benutzername"),
    ("Password", "Passwort"),
    ("Again", "Nochmals"),
    ("Computer name", "Computername"),
    ("Log in by itself when the computer starts", "Beim Start von selbst anmelden"),
    ("Your user name: lower case letters and digits, a letter first (such as \"ada\").", "Ihr Benutzername: Kleinbuchstaben und Ziffern, zuerst ein Buchstabe (etwa „ada“)."),
    ("\"{}\" belongs to the system. Choose another name.", "„{}“ gehört dem System. Wählen Sie einen anderen Namen."),
    ("Choose a password.", "Wählen Sie ein Passwort."),
    ("The two passwords are not the same.", "Die beiden Passwörter sind nicht gleich."),
    ("The computer's name: letters, digits and dashes.", "Der Name des Computers: Buchstaben, Ziffern und Bindestriche."),
    ("Choose a time zone.", "Wählen Sie eine Zeitzone."),
    ("Keyboard", "Tastatur"),
    ("Time zone: {}", "Zeitzone: {}"),
    ("Find a city", "Stadt suchen"),
    ("Ready to install", "Bereit zur Installation"),
    ("The whole disk {} ({}, {})", "Die ganze Festplatte {} ({}, {})"),
    ("{} next to Windows", "{} neben Windows"),
    ("{} of free space next to macOS", "{} freier Platz neben macOS"),
    ("The partition {} ({}) on {}", "Die Partition {} ({}) auf {}"),
    ("Computer", "Computer"),
    ("Time zone", "Zeitzone"),
    (", logged in by itself", ", von selbst angemeldet"),
    ("Everything on {} is erased. Copy what you need to keep elsewhere first.", "Alles auf {} wird gelöscht. Kopieren Sie vorher, was Sie behalten wollen."),
    ("Windows' drive is made smaller; its files stay. Resizing is never without risk: copy what you cannot lose first.", "Das Laufwerk von Windows wird verkleinert; seine Dateien bleiben. Verkleinern ist nie ohne Risiko: Sichern Sie vorher, was Sie nicht verlieren dürfen."),
    ("One new partition is made in the free space. Nothing else is changed.", "Im freien Platz wird eine neue Partition angelegt. Sonst wird nichts geändert."),
    ("Everything on {} is erased; the other partitions stay. At every start a menu lists the systems on this computer.", "Alles auf {} wird gelöscht; die anderen Partitionen bleiben. Bei jedem Start zeigt ein Menü die Systeme auf diesem Computer."),
    ("Installing Megabyte", "Megabyte wird installiert"),
    ("This takes a few minutes. The computer can be used meanwhile, but do not switch it off.", "Das dauert ein paar Minuten. Sie können den Computer inzwischen benutzen, aber schalten Sie ihn nicht aus."),
    ("Megabyte is installed", "Megabyte ist installiert"),
    ("Take out the USB stick or DVD, then start the computer again. Log in with the password you chose.", "Nehmen Sie den USB-Stick oder die DVD heraus und starten Sie den Computer neu. Melden Sie sich mit dem gewählten Passwort an."),
    ("Restart now", "Jetzt neu starten"),
    ("Later", "Später"),
    ("Megabyte could not be installed", "Megabyte konnte nicht installiert werden"),
    ("{}. Nothing more was changed after that.", "{}. Danach wurde nichts mehr geändert."),
    ("Show the log", "Protokoll zeigen"),
    ("Continue", "Weiter"),
    ("Back", "Zurück"),
    ("Setup has to finish first.", "Die Installation muss erst fertig werden."),
    ("Starting…", "Wird gestartet …"),
    ("Start the computer from the Megabyte USB stick or DVD to install it.", "Starten Sie den Computer vom USB-Stick oder der DVD mit Megabyte, um es zu installieren."),
    ("There is no disk to install on: Megabyte needs at least 4 GB that are not the stick it runs from.", "Es gibt keine Festplatte zum Installieren: Megabyte braucht mindestens 4 GB, die nicht der Stick sind, von dem es läuft."),
    ("it ended without a word", "es endete ohne ein Wort"),
];

/// kilobyte-install's and the partition manager's words ("{}": anything).
const BACK_END_DE: &[(&str, &str)] = &[
    // how far it is
    ("Preparing {}...", "{} wird vorbereitet …"),
    ("Adding one partition in the free space...", "Im freien Platz wird eine Partition angelegt …"),
    ("Creating the file system...", "Das Dateisystem wird angelegt …"),
    ("Checking the Windows drive...", "Das Windows-Laufwerk wird geprüft …"),
    ("Making the Windows drive smaller (this can take a while)...", "Das Windows-Laufwerk wird verkleinert (das kann dauern) …"),
    ("Adding Megabyte's partition...", "Die Partition für Megabyte wird angelegt …"),
    ("Erasing and partitioning {}...", "{} wird gelöscht und aufgeteilt …"),
    ("Creating file systems...", "Die Dateisysteme werden angelegt …"),
    ("Copying files... ({} of {} MB)", "Dateien werden kopiert … ({} von {} MB)"),
    ("Configuring the system...", "Das System wird eingerichtet …"),
    ("Creating your account...", "Ihr Konto wird angelegt …"),
    ("Removing the live system tools...", "Die Werkzeuge des Live-Systems werden entfernt …"),
    ("Installing the boot loader...", "Der Bootloader wird installiert …"),
    ("Finishing...", "Wird abgeschlossen …"),
    ("Done.", "Fertig."),
    // what is wrong with the answers
    ("the computer's name: only letters, digits and dashes", "der Name des Computers: nur Buchstaben, Ziffern und Bindestriche"),
    ("the user name: lower case letters, digits, - and _, a letter first", "der Benutzername: Kleinbuchstaben, Ziffern, - und _, zuerst ein Buchstabe"),
    ("\"{}\" is reserved by the system", "„{}“ ist für das System reserviert"),
    ("the password is empty", "das Passwort ist leer"),
    ("the keyboard", "die Tastatur"),
    ("the time zone", "die Zeitzone"),
    ("{} is not a disk to install on", "{} ist keine Festplatte zum Installieren"),
    ("Windows' drive cannot be shared", "das Laufwerk von Windows kann nicht geteilt werden"),
    ("the room for the new system", "der Platz für das neue System"),
    ("this is no Mac", "das ist kein Mac"),
    ("that free space is not there", "dieser freie Platz ist nicht da"),
    ("{} is not a partition", "{} ist keine Partition"),
    ("{} cannot be used: {}", "{} kann nicht verwendet werden: {}"),
    ("{} is smaller than 4 GB", "{} ist kleiner als 4 GB"),
    ("{} has no boot partition (EFI): make one of 512 MB first", "{} hat keine Boot-Partition (EFI): Legen Sie zuerst eine mit 512 MB an"),
    ("{} needs a BIOS boot partition of 1 MB first", "{} braucht zuerst eine BIOS-Boot-Partition mit 1 MB"),
    ("{} is a boot partition, not one to install on", "{} ist eine Boot-Partition, keine zum Installieren"),
    ("where to install", "wohin installiert wird"),
    ("not running from the live medium", "nicht vom Live-Medium gestartet"),
    ("this computer runs from its own disk already", "dieser Computer läuft schon von seiner eigenen Festplatte"),
    // what went wrong while installing
    ("failed at line {}", "Fehler in Zeile {}"),
    ("no partition could be added: the rest of the disk is as it was", "es konnte keine Partition angelegt werden: der Rest der Festplatte ist, wie er war"),
    ("the Windows drive has errors: run ScanDisk in Windows, then Setup again", "das Windows-Laufwerk hat Fehler: Starten Sie ScanDisk in Windows, dann erneut die Installation"),
    ("the Windows drive reports errors after resizing: see the log", "das Windows-Laufwerk meldet nach dem Verkleinern Fehler: siehe Protokoll"),
    ("the new partition did not appear", "die neue Partition ist nicht erschienen"),
    // why a partition stays as it is
    ("the computer runs from it", "der Computer läuft davon"),
    ("it is the swap area in use", "es ist der Auslagerungsbereich in Verwendung"),
    ("it is not there", "es ist nicht da"),
    ("it belongs to macOS or to the Mac", "es gehört zu macOS oder zum Mac"),
    ("only partitions Megabyte made can be changed on a Mac", "auf einem Mac können nur Partitionen von Megabyte geändert werden"),
    ("it holds the swap area in use", "darauf ist der Auslagerungsbereich in Verwendung"),
    // the partition manager
    ("That space is not free any more.", "Dieser Platz ist nicht mehr frei."),
    ("The partition table cannot be read.", "Die Partitionstabelle kann nicht gelesen werden."),
    ("The partition does not fit there.", "Die Partition passt dort nicht hin."),
    ("The partition could not be made.", "Die Partition konnte nicht angelegt werden."),
    ("The table is not what it should be. Nothing more is done (saved in {}).", "Die Tabelle ist nicht, wie sie sein sollte. Es wird nichts mehr getan (gesichert in {})."),
    ("The table did not change the way it should have. Nothing else was done.", "Die Tabelle hat sich nicht wie erwartet geändert. Sonst wurde nichts getan."),
    ("Refused: {}.", "Abgelehnt: {}."),
    ("It could not be removed.", "Sie konnte nicht entfernt werden."),
    ("Could not tell which partition that is.", "Es ist nicht klar, welche Partition das ist."),
    ("{} has a partition table already.", "{} hat schon eine Partitionstabelle."),
    ("There is a file system on all of {}.", "Auf ganz {} ist ein Dateisystem."),
    ("The table could not be made.", "Die Tabelle konnte nicht angelegt werden."),
    ("Something on {} is in use and could not be closed.", "Etwas auf {} ist in Verwendung und konnte nicht geschlossen werden."),
];

/// The time zones there are: Region/City.
fn zones() -> Vec<String> {
    let base = std::path::Path::new("/usr/share/zoneinfo");
    let mut v = vec![];
    for region in ["Africa", "America", "Antarctica", "Asia", "Atlantic", "Australia", "Europe", "Indian", "Pacific"] {
        let mut stack = vec![base.join(region)];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(rel) = p.strip_prefix(base) {
                    v.push(rel.display().to_string());
                }
            }
        }
    }
    v.sort();
    v.push("UTC".into());
    v
}

impl Native for Setup {
    fn title(&self) -> String {
        self.t("Install Megabyte")
    }
    fn size(&self) -> (i32, i32) {
        (780, 540)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        self.spots.clear();
        self.origin = (r.x, r.y);
        c.fill(r, l.panel);
        // the steps at the side
        let side = Rect::new(r.x, r.y, SIDE, r.h);
        c.fill(side, mix(l.panel, l.accent, 22));
        c.fill(Rect::new(side.right(), r.y, 1, r.h), mix(l.panel, l.accent, 70));
        crate::icons::logo(c, side.x + 24, side.y + 26, 5, [l.accent, mix(l.accent, 0xffe3a3, 150)]);
        c.text_big(side.x + 72, side.y + 26, "Megabyte", l.text, 1);
        c.text(side.x + 72, side.y + 44, &self.t("Setup"), l.dim);
        let now = self.step.min(4);
        for (i, s) in STEPS.iter().enumerate() {
            let y = side.y + 110 + i as i32 * 38;
            let (dot, ink) = if i <= now { (l.accent, l.text) } else { (mix(l.panel, l.dim, 120), l.dim) };
            let d = Rect::new(side.x + 24, y + 2, 14, 14);
            if i <= now {
                c.round(d, 7, dot);
            } else {
                c.round(d, 7, mix(l.panel, l.dim, 90));
                c.round(d.inset(2), 5, mix(l.panel, l.accent, 22));
            }
            if i < now {
                // (a tick)
                c.fill(Rect::new(d.x + 3, d.y + 7, 2, 2), l.on_accent);
                c.fill(Rect::new(d.x + 5, d.y + 9, 2, 2), l.on_accent);
                c.fill(Rect::new(d.x + 7, d.y + 7, 2, 2), l.on_accent);
                c.fill(Rect::new(d.x + 9, d.y + 5, 2, 2), l.on_accent);
            }
            if i + 1 < STEPS.len() {
                c.fill(Rect::new(d.x + 6, d.bottom() + 3, 2, 18), if i < now { l.accent } else { mix(l.panel, l.dim, 70) });
            }
            c.text_fit(side.x + 50, y + 2, SIDE - 58, &self.t(s), ink);
        }
        // the page
        let p = Rect::new(side.right() + 28, r.y + 26, r.right() - side.right() - 56, r.h - 100);
        let head = |c: &mut Canvas, t: &str, sub: &str| {
            c.text_big(p.x, p.y, t, l.text, 2);
            let mut y = p.y + 42;
            for line in wrap(sub, p.w) {
                c.text(p.x, y, &line, l.dim);
                y += 18;
            }
            y + 14
        };
        if self.plan.is_none() {
            head(c, &self.t("One moment…"), &self.t("Megabyte looks at this computer's disks."));
            return;
        }
        if let Some(why) = self.plan.as_ref().and_then(|p| p.fail.clone()) {
            let why = if self.de { german(&why).map(str::to_string).unwrap_or_else(|| self.back_end(&why)) } else { megabyte_words(&why) };
            let y = head(c, &self.t("Megabyte cannot be installed here"), &why);
            let b = Rect::new(p.x, y + 10, 120, 32);
            button(c, b, &self.t("Close"), l, true);
            self.spots.push((b, "close".into()));
            return;
        }
        match self.step {
            0 => {
                let y = head(c, &self.t("Welcome"), &self.t("Setup copies Megabyte from this stick onto the computer's disk. It asks a few questions first; nothing is changed until you press Install."));
                for (i, t) in ["It takes a few minutes.", "What you set up here (Wi-Fi, keyboard, colours) comes along.", "Afterwards the computer starts Megabyte by itself, without the stick."].iter().enumerate() {
                    let yy = y + i as i32 * 30;
                    c.round(Rect::new(p.x, yy + 3, 10, 10), 5, l.accent);
                    c.text_fit(p.x + 20, yy, p.w - 20, &self.t(t), l.text);
                }
                // the language, in both
                let ly = p.bottom() - 62;
                c.text(p.x, ly, "Language · Sprache", l.dim);
                for (i, (t, de)) in [("English", false), ("Deutsch", true)].iter().enumerate() {
                    let q = Rect::new(p.x + i as i32 * 124, ly + 22, 114, 30);
                    let on = self.de == *de;
                    c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
                    if !on {
                        c.chip_in(q, 1, l.panel);
                    }
                    c.text_center(q, t, if on { l.on_accent } else { l.text });
                    self.spots.push((q, format!("lang:{}", if *de { "de" } else { "en" })));
                }
            }
            1 if self.parts_page => {
                let y = head(c, &self.t("Partitions"), &self.t("Choose a partition for Megabyte, or make one in free space. The others stay as they are."));
                self.draw_parts(c, p, y, l);
            }
            1 => {
                let y = head(c, &self.t("Where should Megabyte go?"), "");
                let places = self.plan.as_ref().map(|p| p.places.clone()).unwrap_or_default();
                let mut yy = y;
                let (h, stride) = if places.len() > 4 { (46, 52) } else { (54, 62) };
                for (i, pl) in places.iter().enumerate() {
                    let (t, sub, warn) = match pl {
                        Place::Disk(d, b, what) => (self.tf("The whole disk {}", &[d.trim_start_matches("/dev/")]), self.tf("{}, {}: everything on it is erased", &[&self.bytes_text(*b), what]), true),
                        Place::Windows(part, _, size, used, ..) => (self.t("Next to Windows"), self.tf("{} is {} ({} used); at every start you choose", &[part.trim_start_matches("/dev/"), &self.bytes_text(*size), &self.bytes_text(*used)]), false),
                        Place::Space(_, b) => (self.t("Free space next to macOS"), self.tf("{}; macOS and its files stay as they are", &[&self.bytes_text(*b)]), false),
                        Place::Parts => (self.t("In a partition"), self.t("Make partitions in free space, or choose one; the others stay"), false),
                    };
                    let q = Rect::new(p.x, yy, p.w, h);
                    let on = i == self.place;
                    c.chip(q, if on { l.accent } else { mix(l.panel, l.text, 40) });
                    c.chip_in(q, if on { 2 } else { 1 }, if on { mix(l.panel, l.accent, 40) } else { l.panel });
                    crate::icons::draw(c, q.x + 12, q.y + 11, 2, match pl { Place::Disk(..) => "Install", Place::Windows(..) => "OpenX", Place::Space(..) => "mb:files", Place::Parts => "Spreadsheet" }, "", "system");
                    c.text_fit(q.x + 56, q.y + 11, q.w - 66, &t, l.text);
                    c.text_fit(q.x + 56, q.y + h - 25, q.w - 66, &sub, if warn && on { mix(l.text, 0xe0455a, 160) } else { l.dim });
                    self.spots.push((q, format!("place:{}", i)));
                    yy += stride;
                    if on {
                        if let Place::Windows(_, _, size, _, least, most) = pl {
                            let m = Rect::new(p.x + 16, yy, p.w - 32, 22);
                            meter(c, m, ((self.room - least) / (GB / 4)) as i32, ((most - least) / (GB / 4)).max(1) as i32, l);
                            self.spots.push((m, "room".into()));
                            c.text_fit(p.x + 16, yy + 28, p.w - 32, &self.tf("{} for Megabyte, {} stay for Windows", &[&self.bytes_text(self.room), &self.bytes_text(size.saturating_sub(self.room))]), l.dim);
                            yy += 56;
                        }
                    }
                }
            }
            2 => {
                let y = head(c, &self.t("You"), &self.t("Your account on this computer. You are its administrator."));
                let rows: [(&str, Field4); 4] = [("User name", Field4::User), ("Password", Field4::Pass), ("Again", Field4::Again), ("Computer name", Field4::Host)];
                for (i, (label, f)) in rows.iter().enumerate() {
                    let yy = y + i as i32 * 44;
                    c.text_fit(p.x, yy + 8, 124, &self.t(label), l.dim);
                    let q = Rect::new(p.x + 130, yy, p.w - 130, 30);
                    let active = self.focus == *f;
                    match f {
                        Field4::User => self.user.draw(c, q, l, active),
                        Field4::Pass => self.pass.draw(c, q, l, active),
                        Field4::Again => self.again.draw(c, q, l, active),
                        Field4::Host => self.host.draw(c, q, l, active),
                    }
                    self.spots.push((q, format!("field:{}", i)));
                }
                let q = Rect::new(p.x, y + 4 * 44 + 6, p.w, 30);
                let sw = Rect::new(q.x, q.y + 4, 40, 22);
                c.round(sw, 11, if self.auto { l.accent } else { mix(l.panel, l.dim, 110) });
                c.round(Rect::new(if self.auto { sw.right() - 20 } else { sw.x + 2 }, sw.y + 2, 18, 18), 9, 0xffffff);
                c.text_fit(q.x + 52, q.y + 8, q.w - 52, &self.t("Log in by itself when the computer starts"), l.text);
                self.spots.push((q, "auto".into()));
            }
            3 => {
                let y = head(c, &self.t("Keyboard and time"), "");
                let half = (p.w - 16) / 2;
                c.text(p.x, y, &self.t("Keyboard"), l.dim);
                let y = y + 20;
                let kb = Rect::new(p.x, y, half, p.bottom() - y);
                well(c, kb, l);
                let rows = (kb.h - 8) / 24;
                let top = (self.keymap as i32 - rows / 2).clamp(0, (KEYBOARDS.len() as i32 - rows).max(0)) as usize;
                for i in (0..KEYBOARDS.len()).skip(top).take(rows as usize) {
                    let q = Rect::new(kb.x + 4, kb.y + 4 + (i - top) as i32 * 24, kb.w - 8, 22);
                    if i == self.keymap {
                        c.chip(q, l.accent);
                    }
                    c.text_fit(q.x + 8, q.y + 4, q.w - 12, self.keyboard(i), if i == self.keymap { l.on_accent } else { l.text });
                    self.spots.push((q, format!("kb:{}", i)));
                }
                let tx = p.x + half + 16;
                c.text_fit(tx, y - 20, half, &self.tf("Time zone: {}", &[&self.tz.replace('_', " ")]), l.dim);
                let f = Rect::new(tx, y, half, 28);
                self.tz_find.draw(c, f, l, true);
                if self.tz_find.text.is_empty() {
                    c.text(f.x + 8, f.y + 7, &self.t("Find a city"), mix(l.dim, l.well, 80));
                }
                let list = Rect::new(tx, f.bottom() + 6, half, p.bottom() - f.bottom() - 6);
                well(c, list, l);
                let rows = ((list.h - 8) / 22) as usize;
                let shown: Vec<String> = self.shown_zones().into_iter().cloned().collect();
                self.tz_top = self.tz_top.min(shown.len().saturating_sub(rows));
                for (i, z) in shown.iter().enumerate().skip(self.tz_top).take(rows) {
                    let q = Rect::new(list.x + 4, list.y + 4 + (i - self.tz_top) as i32 * 22, list.w - 8, 20);
                    let on = *z == self.tz;
                    if on {
                        c.chip(q, l.accent);
                    }
                    c.text_fit(q.x + 8, q.y + 3, q.w - 12, &z.replace('_', " "), if on { l.on_accent } else { l.text });
                    self.spots.push((q, format!("tz:{}", z)));
                }
            }
            4 => {
                let y = head(c, &self.t("Ready to install"), "");
                let chosen = self.chosen.as_ref().and_then(|d| self.plan.as_ref()?.part(d).cloned()).unwrap_or_default();
                let short = |d: &str| d.trim_start_matches("/dev/").to_string();
                let place = match self.place() {
                    Some(Place::Disk(d, b, w)) => self.tf("The whole disk {} ({}, {})", &[&short(d), &self.bytes_text(*b), w]),
                    Some(Place::Windows(..)) => self.tf("{} next to Windows", &[&self.bytes_text(self.room)]),
                    Some(Place::Space(_, b)) => self.tf("{} of free space next to macOS", &[&self.bytes_text(*b)]),
                    Some(Place::Parts) => self.tf("The partition {} ({}) on {}", &[&short(&chosen.dev), &self.bytes_text(chosen.bytes), &short(&chosen.disk)]),
                    None => String::new(),
                };
                let lines = [
                    (self.t("Where"), place),
                    (self.t("You"), format!("{}{}", self.user.get(), if self.auto { self.t(", logged in by itself") } else { String::new() })),
                    (self.t("Computer"), self.host.get()),
                    (self.t("Keyboard"), self.keyboard(self.keymap).to_string()),
                    (self.t("Time zone"), self.tz.replace('_', " ")),
                ];
                for (i, (k, v)) in lines.iter().enumerate() {
                    let yy = y + i as i32 * 28;
                    c.text_fit(p.x, yy, 104, k, l.dim);
                    c.text_fit(p.x + 110, yy, p.w - 110, v, l.text);
                }
                let warn = match self.place() {
                    Some(Place::Disk(d, ..)) => self.tf("Everything on {} is erased. Copy what you need to keep elsewhere first.", &[&short(d)]),
                    Some(Place::Windows(..)) => self.t("Windows' drive is made smaller; its files stay. Resizing is never without risk: copy what you cannot lose first."),
                    Some(Place::Parts) => self.tf("Everything on {} is erased; the other partitions stay. At every start a menu lists the systems on this computer.", &[&short(&chosen.dev)]),
                    _ => self.t("One new partition is made in the free space. Nothing else is changed."),
                };
                let box_ = Rect::new(p.x, y + 150, p.w, 76);
                c.chip(box_, mix(l.panel, 0xe0455a, 60));
                for (i, line) in wrap(&warn, box_.w - 24).iter().take(3).enumerate() {
                    c.text(box_.x + 12, box_.y + 12 + i as i32 * 18, line, l.text);
                }
            }
            5 => {
                let y = head(c, &self.t("Installing Megabyte"), &self.t("This takes a few minutes. The computer can be used meanwhile, but do not switch it off."));
                let m = Rect::new(p.x, y + 10, p.w, 26);
                meter(c, m, self.progress.0, 100, l);
                c.text_fit(p.x, y + 48, p.w - 50, &self.back_end(&self.progress.1), l.dim);
                c.text(p.right() - text_width(&format!("{}%", self.progress.0)), y + 48, &format!("{}%", self.progress.0), l.text);
            }
            _ => match &self.done {
                Some(Ok(())) => {
                    let y = head(c, &self.t("Megabyte is installed"), &self.t("Take out the USB stick or DVD, then start the computer again. Log in with the password you chose."));
                    for (i, (t, id)) in [("Restart now", "restart"), ("Later", "close")].iter().enumerate() {
                        let b = Rect::new(p.x + i as i32 * 160, y + 10, 150, 32);
                        button(c, b, &self.t(t), l, i == 0);
                        self.spots.push((b, id.to_string()));
                    }
                }
                Some(Err(why)) => {
                    let why = if self.de { german(why).map(str::to_string).unwrap_or_else(|| self.back_end(why)) } else { why.clone() };
                    let y = head(c, &self.t("Megabyte could not be installed"), &self.tf("{}. Nothing more was changed after that.", &[&why]));
                    for (i, (t, id)) in [("Show the log", "log"), ("Close", "close")].iter().enumerate() {
                        let b = Rect::new(p.x + i as i32 * 160, y + 10, 150, 32);
                        button(c, b, &self.t(t), l, false);
                        self.spots.push((b, id.to_string()));
                    }
                }
                None => {}
            },
        }
        // what is wrong, and the way on
        if self.step < 5 {
            let by = r.bottom() - 52;
            c.fill(Rect::new(side.right() + 1, by - 12, r.right() - side.right() - 1, 1), mix(l.panel, l.text, 30));
            let next = Rect::new(r.right() - 28 - 130, by, 130, 32);
            let back = Rect::new(next.x - 116, by, 106, 32);
            if !self.said.is_empty() {
                let w = if self.step > 0 { back.x - p.x - 10 } else { next.x - p.x - 10 };
                let lines = wrap(&self.said, w);
                let y0 = if lines.len() > 1 { by - 2 } else { by + 8 };
                for (i, line) in lines.iter().take(2).enumerate() {
                    c.text(p.x, y0 + i as i32 * 18, line, mix(l.text, 0xe0455a, 170));
                }
            }
            button(c, next, &self.t(if self.step == 4 { "Install" } else { "Continue" }), l, true);
            self.spots.push((next, "next".into()));
            if self.step > 0 {
                button(c, back, &self.t("Back"), l, false);
                self.spots.push((back, "back".into()));
            }
        }
    }
    fn key(&mut self, k: &Key) -> bool {
        if self.step >= 5 {
            return false;
        }
        match (self.step, k.sym) {
            (_, Sym::Enter) => self.next(),
            (_, Sym::Esc) => self.back(),
            (1, Sym::Up) if self.parts_page => {
                let i = self.prow.saturating_sub(1);
                self.choose_row(i);
            }
            (1, Sym::Down) if self.parts_page => {
                let i = self.prow + 1;
                self.choose_row(i);
            }
            (1, Sym::Up) => self.place = self.place.saturating_sub(1),
            (1, Sym::Down) => self.place = (self.place + 1).min(self.plan.as_ref().map_or(0, |p| p.places.len().saturating_sub(1))),
            (2, Sym::Tab) | (2, Sym::Down) => {
                self.focus = match self.focus { Field4::User => Field4::Pass, Field4::Pass => Field4::Again, Field4::Again => Field4::Host, Field4::Host => Field4::User };
            }
            (2, Sym::Up) => {
                self.focus = match self.focus { Field4::User => Field4::Host, Field4::Pass => Field4::User, Field4::Again => Field4::Pass, Field4::Host => Field4::Again };
            }
            (2, _) => {
                let f = self.focus;
                if !self.field(f).key(k) {
                    return false;
                }
                self.said.clear();
            }
            (3, Sym::Up) => self.keymap = self.keymap.saturating_sub(1),
            (3, Sym::Down) => self.keymap = (self.keymap + 1).min(KEYBOARDS.len() - 1),
            (3, _) => {
                if !self.tz_find.key(k) {
                    return false;
                }
                self.tz_top = 0;
                // (one that is found is chosen)
                if let Some(z) = self.shown_zones().first().map(|z| z.to_string()) {
                    self.tz = z;
                }
            }
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        // (the spots are where they were drawn)
        let _ = r;
        let (x, y) = (x + self.origin.0, y + self.origin.1);
        if let Mouse::Wheel(n) = m {
            if self.step == 3 {
                self.tz_top = (self.tz_top as i32 + n).max(0) as usize;
                return true;
            }
            if self.step == 1 && self.parts_page {
                let i = (self.prow as i32 + n.signum()).max(0) as usize;
                self.choose_row(i);
                return true;
            }
            return false;
        }
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        let Some((q, id)) = self.spots.iter().find(|(q, _)| q.contains(x, y)).cloned() else { return false };
        let busy = matches!(self.work, Some(Work::Changing(_)));
        match id.split_once(':') {
            Some(("place", i)) => {
                self.place = i.parse().unwrap_or(0);
                self.said.clear();
                if m == Mouse::Double {
                    self.next();
                }
            }
            Some(("lang", w)) => {
                // (the whole desktop with it, for this session)
                self.de = w == "de";
                crate::words::set_german(self.de);
            }
            Some(("pdisk", i)) if !busy => self.choose_disk(i.parse().unwrap_or(0)),
            Some(("prow", i)) if !busy => {
                let i = i.parse().unwrap_or(0);
                if i != self.prow || !self.sure {
                    self.choose_row(i);
                }
                if m == Mouse::Double && self.chosen.is_some() {
                    self.next();
                }
            }
            Some(("pb", b)) if !busy => self.part_button(b),
            Some(("field", i)) => {
                self.focus = [Field4::User, Field4::Pass, Field4::Again, Field4::Host][i.parse::<usize>().unwrap_or(0).min(3)];
                let f = self.focus;
                self.field(f).click(x - q.x, q.w);
            }
            Some(("kb", i)) => self.keymap = i.parse().unwrap_or(0),
            Some(("tz", z)) => self.tz = z.to_string(),
            _ => match id.as_str() {
                "next" => self.next(),
                "back" => self.back(),
                "auto" => self.auto = !self.auto,
                "room" => {
                    if let Some(Place::Windows(_, _, _, _, least, most)) = self.place().cloned() {
                        let part = (x - q.x).clamp(0, q.w) as u64 * (most - least) / q.w.max(1) as u64;
                        self.room = (least + part / (GB / 4) * (GB / 4)).clamp(least, most);
                    }
                }
                "newsize" if !busy => {
                    if let Some(Row::G(g)) = self.prows().get(self.prow).cloned() {
                        let span = g.bytes.saturating_sub(LEAST);
                        let part = (x - q.x).clamp(0, q.w) as u64 * span / q.w.max(1) as u64;
                        // (a quarter of a GB at a time; the far end is all of it)
                        self.new_size = if x >= q.right() - 4 { g.bytes } else { (LEAST + part / (GB / 4) * (GB / 4)).clamp(LEAST, g.bytes) };
                    }
                }
                "restart" => self.asks.push(Ask::Start("Restart".into())),
                "log" => self.asks.push(Ask::Open(LOG.into(), false)),
                "close" => self.asks.push(Ask::Close),
                _ => return false,
            },
        }
        true
    }
    fn tick(&mut self) -> bool {
        match self.work.take() {
            Some(Work::Asking(rx)) => match rx.try_recv() {
                Ok(t) => {
                    self.take_plan(parse_plan(&t));
                    true
                }
                Err(_) => {
                    self.work = Some(Work::Asking(rx));
                    false
                }
            },
            Some(Work::Changing(rx)) => match rx.try_recv() {
                Ok((ok, said, plan)) => {
                    self.changed(ok, &said, &plan);
                    true
                }
                Err(_) => {
                    self.work = Some(Work::Changing(rx));
                    false
                }
            },
            Some(Work::Running(since, rx)) => {
                if let Ok(t) = std::fs::read_to_string(PROGRESS) {
                    if let Some((n, w)) = t.trim().split_once(' ') {
                        self.progress = (n.parse().unwrap_or(self.progress.0), w.to_string());
                    }
                }
                match rx.try_recv() {
                    Ok(said) => self.finished(&said),
                    Err(_) => self.work = Some(Work::Running(since, rx)),
                }
                true
            }
            None => false,
        }
    }
    fn lively(&self) -> bool {
        matches!(self.work, Some(Work::Running(..)) | Some(Work::Changing(_)))
    }
    fn closing(&mut self) -> bool {
        // (the disk is being written: it has to finish)
        if self.lively() {
            self.said = self.t("Setup has to finish first.");
            return false;
        }
        true
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn dump(&self) -> String {
        format!("step {} {}{} {}", self.step, STEPS.get(self.step).unwrap_or(&""), if self.parts_page && self.step == 1 { " (partitions)" } else { "" }, self.said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "keymap\tde\ntz\tEurope/Vienna\nhost\tmegabyte\nwindows\t/dev/sda1\t/dev/sda\t21474836480\t4294967296\t3221225472\t16106127360\ndisk\t/dev/sda\t64424509440\tsata\tWDC Blue\ndisk\t/dev/nvme0n1\t512110190592\t-\tSamsung SSD\n";

    /// A PC with UEFI and two disks: one with Windows 10 and free space, one without a table.
    const PARTS: &str = "keymap\tus\ntz\tEurope/Vienna\nhost\tmegabyte\n\
        disk\t/dev/sda\t139586437120\tsata\tWDC Blue\ndisk\t/dev/sdb\t32212254720\tusb\tStick\nfirmware\tuefi\n\
        table\t/dev/sda\tgpt\n\
        part\t/dev/sda\t/dev/sda1\t1048576\t104857600\tvfat\tSYSTEM\tefi\t-\n\
        part\t/dev/sda\t/dev/sda2\t105906176\t64424509440\tntfs\tWindows\t-\t-\n\
        part\t/dev/sda\t/dev/sda3\t64530415616\t2147483648\text4\tsmall\t-\t-\n\
        part\t/dev/sda\t/dev/sda5\t66677899264\t8589934592\tswap\t-\t-\tit is the swap area in use\n\
        free\t/dev/sda\t147007488\t104857600\t75267833856\t53687091200\n\
        table\t/dev/sdb\t-\n";

    #[test]
    fn the_plan_is_read() {
        let p = parse_plan(PLAN);
        assert_eq!((p.keymap.as_str(), p.tz.as_str(), p.places.len()), ("de", "Europe/Vienna", 3));
        assert!(matches!(&p.places[0], Place::Windows(part, disk, _, _, least, _) if part == "/dev/sda1" && disk == "/dev/sda" && *least == 3 * GB));
        assert_eq!(p.places[2], Place::Disk("/dev/nvme0n1".into(), 512110190592, "Samsung SSD".into()));
        assert!(parse_plan("fail\tnot running from the live medium\n").fail.is_some());
        assert!(parse_plan("keymap\tus\n").fail.is_some(), "(no disk)");
        assert_eq!(size_text(3 * GB / 2), "1.5 GB");
        assert_eq!(size_text(512 * MIB), "512 MB");
        // the partitions
        let p = parse_plan(PARTS);
        assert_eq!(p.places.last(), Some(&Place::Parts));
        assert!(p.uefi);
        assert_eq!(p.table("/dev/sda"), "gpt");
        assert_eq!(p.table("/dev/sdb"), "");
        assert_eq!(p.parts.len(), 4);
        assert_eq!(p.parts[0], Part { disk: "/dev/sda".into(), dev: "/dev/sda1".into(), start: 1048576, bytes: 104857600, fs: "vfat".into(), label: "SYSTEM".into(), role: "efi".into(), why: None });
        assert_eq!(p.parts[3].why.as_deref(), Some("it is the swap area in use"));
        assert_eq!(p.gaps, vec![Gap { disk: "/dev/sda".into(), first: 147007488, sectors: 104857600, start: 75267833856, bytes: 53687091200 }]);
        let rows = p.rows("/dev/sda");
        assert!(matches!(&rows[4], Row::G(_)), "(the free space is last: {:?})", rows);
        assert_eq!(p.boot_needed("/dev/sda"), None);
        // (without partitions said, no such place: as before)
        assert!(!parse_plan(PLAN).places.contains(&Place::Parts));
        // (a Mac: its free space only)
        assert!(!parse_plan("space\t1:2\t3\ntable\t/dev/nvme0n1\tgpt\n").places.contains(&Place::Parts));
    }

    #[test]
    fn one_goes_through_and_installs() {
        let mut s = Setup::with_plan(PLAN);
        let mut c = Canvas::new(780, 540);
        let r = Rect::new(0, 0, 780, 540);
        let l = &crate::look::LOOKS[0];
        let press = |s: &mut Setup, c: &mut Canvas, id: &str| {
            s.draw(c, r, l);
            let q = s.spots.iter().find(|(_, i)| i == id).unwrap_or_else(|| panic!("{} on step {}", id, s.step)).0;
            s.mouse(Mouse::Down(1), q.x + 3, q.y + 3, r);
        };
        assert_eq!(s.keymap, 2, "(German, as the live system has it)");
        press(&mut s, &mut c, "next");
        // the whole second disk
        press(&mut s, &mut c, "place:2");
        press(&mut s, &mut c, "next");
        assert_eq!(s.step, 2);
        // what is wrong is said, and nothing goes on
        s.user = Field::new("Ada");
        press(&mut s, &mut c, "next");
        assert!(s.step == 2 && s.said.contains("lower case"));
        s.user = Field::new("ada");
        s.pass = Field::new("pw");
        s.again = Field::new("px");
        s.next();
        assert!(s.said.contains("not the same"));
        s.again = Field::new("pw");
        press(&mut s, &mut c, "auto");
        s.next();
        assert_eq!(s.step, 3);
        s.draw(&mut c, r, l);
        s.next();
        assert_eq!(s.step, 4);
        let a = s.answers();
        for want in ["MODE=disk\n", "DISK=/dev/nvme0n1\n", "KEYMAP=de\n", "TZONE=Europe/Vienna\n", "HOST=megabyte\n", "NAME=ada\n", "PW1=pw\n", "AUTOLOGIN=yes\n"] {
            assert!(a.contains(want), "{}: {}", want, a);
        }
        // back and to Windows: the room for Megabyte
        s.step = 1;
        press(&mut s, &mut c, "place:0");
        assert!(s.answers().contains("MODE=alongside\nKB_SIZE=16106127360\n"));
        s.draw(&mut c, r, l);
        let m = s.spots.iter().find(|(_, i)| i == "room").unwrap().0;
        s.mouse(Mouse::Down(1), m.x, m.y + 3, r);
        assert_eq!(s.room, 3 * GB);
        // the installer's answer
        s.step = 5;
        s.finished("ok\t/dev/sda\n");
        assert_eq!((s.step, s.done.clone()), (6, Some(Ok(()))));
        s.draw(&mut c, r, l);
        press(&mut s, &mut c, "restart");
        assert_eq!(s.asks(), vec![Ask::Start("Restart".into())]);
        s.finished("fail\tKilobyte could not copy the files\n");
        assert_eq!(s.done, Some(Err("Megabyte could not copy the files".into())));
    }

    #[test]
    fn partitions_are_made_and_chosen() {
        let mut s = Setup::with_plan(PARTS);
        let mut c = Canvas::new(780, 540);
        let r = Rect::new(0, 0, 780, 540);
        let l = &crate::look::LOOKS[0];
        let press = |s: &mut Setup, c: &mut Canvas, id: &str| {
            s.draw(c, r, l);
            let q = s.spots.iter().find(|(_, i)| i == id).unwrap_or_else(|| panic!("{} on step {} ({:?})", id, s.step, s.spots.iter().map(|x| &x.1).collect::<Vec<_>>())).0;
            s.mouse(Mouse::Down(1), q.x + 3, q.y + 3, r);
        };
        s.step = 1;
        let parts = s.plan.as_ref().unwrap().places.len() - 1;
        press(&mut s, &mut c, &format!("place:{}", parts));
        press(&mut s, &mut c, "next");
        assert!(s.parts_page && s.step == 1, "(first the partitions)");
        // the free space is chosen by itself, all of it for a new partition
        assert_eq!((s.prow, s.new_size), (4, 50 * GB));
        s.draw(&mut c, r, l);
        assert!(!s.spots.iter().any(|(_, i)| i == "pb:boot"), "(it has its boot partition)");
        // nothing chosen yet: it does not go on
        press(&mut s, &mut c, "next");
        assert!(s.parts_page && s.said.contains("Choose a partition"));
        // a small one cannot be chosen, the swap in use cannot be deleted
        press(&mut s, &mut c, "prow:2");
        assert_eq!(s.chosen, None);
        press(&mut s, &mut c, "prow:3");
        s.draw(&mut c, r, l);
        assert!(!s.spots.iter().any(|(_, i)| i == "pb:delete"));
        // a new one of 20 GB in the free space
        press(&mut s, &mut c, "prow:4");
        s.new_size = 20 * GB;
        press(&mut s, &mut c, "pb:make");
        assert_eq!(s.ran.last().unwrap(), &["create", "/dev/sda", "147007488", &(20 * GB / 512).to_string(), "ext4", "megabyte"].map(String::from).to_vec());
        // the disk after it: the new partition is the one
        let after = PARTS.replace("free\t/dev/sda\t147007488\t104857600\t75267833856\t53687091200\n", "part\t/dev/sda\t/dev/sda4\t75267833856\t21474836480\text4\tmegabyte\t-\t-\nfree\t/dev/sda\t188948480\t62914560\t96742670336\t32212254720\n");
        s.changed(true, "", &after);
        assert_eq!(s.chosen.as_deref(), Some("/dev/sda4"));
        assert!(s.note.contains("20.0 GB"), "{}", s.note);
        // deleting asks twice
        press(&mut s, &mut c, "pb:delete");
        assert!(s.sure && s.ran.len() == 1);
        press(&mut s, &mut c, "pb:delete");
        assert_eq!(s.ran.last().unwrap(), &["erase", "/dev/sda4"].map(String::from).to_vec());
        assert_eq!(s.chosen, None);
        s.changed(false, "Refused: the computer runs from it.", &after);
        assert_eq!(s.note, "Refused: the computer runs from it.");
        // chosen again, on it goes
        press(&mut s, &mut c, "prow:4");
        assert_eq!(s.chosen.as_deref(), Some("/dev/sda4"));
        press(&mut s, &mut c, "next");
        assert_eq!(s.step, 2);
        assert!(s.answers().starts_with("MODE=part\nPART=/dev/sda4\n"));
        // back: to the partitions, then to the places
        s.back();
        assert!(s.step == 1 && s.parts_page);
        s.back();
        assert!(s.step == 1 && !s.parts_page);
        // the disk without a table
        s.next();
        press(&mut s, &mut c, "pdisk:1");
        press(&mut s, &mut c, "pb:table");
        assert_eq!(s.ran.last().unwrap(), &["table", "/dev/sdb"].map(String::from).to_vec());
        // a disk without a boot partition
        let mut b = Setup::with_plan(&after.replace("\tvfat\tSYSTEM\tefi\t-", "\tntfs\tRecovery\t-\t-"));
        b.step = 1;
        b.place = b.plan.as_ref().unwrap().places.len() - 1;
        b.next();
        b.choose_row(4);
        b.next();
        assert!(b.said.contains("boot partition (EFI)"), "{}", b.said);
        b.choose_row(5);
        b.draw(&mut c, r, l);
        press(&mut b, &mut c, "pb:boot");
        assert_eq!(b.ran.last().unwrap(), &["create", "/dev/sda", "188948480", "1048576", "efi", "EFI"].map(String::from).to_vec());
    }

    #[test]
    fn in_german() {
        let mut s = Setup::with_plan(PARTS);
        s.de = true;
        let mut c = Canvas::new(780, 540);
        let r = Rect::new(0, 0, 780, 540);
        let l = &crate::look::LOOKS[0];
        assert_eq!(s.title(), "Megabyte installieren");
        s.step = 2;
        s.user = Field::new("Ada");
        s.next();
        assert!(s.said.starts_with("Ihr Benutzername"), "{}", s.said);
        s.user = Field::new("root");
        s.next();
        assert_eq!(s.said, "„root“ gehört dem System. Wählen Sie einen anderen Namen.");
        assert_eq!(s.bytes_text(3 * GB / 2), "1,5 GB");
        assert_eq!(s.keyboard(3), "Deutsch (Österreich)");
        assert_eq!(s.back_end("Copying files... (1210 of 2890 MB)"), "Dateien werden kopiert … (1210 von 2890 MB)");
        assert_eq!(s.back_end("Refused: the computer runs from it."), "Abgelehnt: der Computer läuft davon.");
        assert_eq!(s.back_end("/dev/sda3 cannot be used: it is the swap area in use"), "/dev/sda3 kann nicht verwendet werden: es ist der Auslagerungsbereich in Verwendung");
        assert_eq!(s.back_end("Kilobyte is new"), "Megabyte is new", "(what is not known stays)");
        // every page draws, and the words fit their places
        for step in 0..5 {
            s.step = step;
            s.draw(&mut c, r, l);
        }
        // the first page chooses the language, a German keyboard chooses German
        s.step = 0;
        s.draw(&mut c, r, l);
        let q = s.spots.iter().find(|(_, i)| i == "lang:en").unwrap().0;
        s.mouse(Mouse::Down(1), q.x + 2, q.y + 2, r);
        assert!(!s.de);
        let mut g = Setup::empty();
        g.take_plan(parse_plan(PLAN));
        assert!(g.de);
        // every word has its German
        for (en, de) in WORDS_DE {
            assert_eq!(en.matches("{}").count(), de.matches("{}").count(), "{}", en);
        }
        for (en, de) in BACK_END_DE {
            assert_eq!(en.matches("{}").count(), de.matches("{}").count(), "{}", en);
        }
    }

    #[test]
    fn patterns() {
        assert_eq!(matches_pattern("Preparing {}...", "Preparing /dev/sda3..."), Some(vec!["/dev/sda3".to_string()]));
        assert_eq!(matches_pattern("Done.", "Done."), Some(vec![]));
        assert_eq!(matches_pattern("Done.", "Done. Now"), None);
        assert_eq!(matches_pattern("{} of {}", "1 of 2"), Some(vec!["1".to_string(), "2".to_string()]));
        assert_eq!(fill("{} von {}", &["1", "2"]), "1 von 2");
    }

    /// (pictures of every page: MB_SHOT=folder)
    #[test]
    fn pages_in_pictures() {
        let Some(dir) = std::env::var_os("MB_SHOT") else { return };
        for (de, plan) in [(false, PLAN), (true, PARTS)] {
            let mut s = Setup::with_plan(plan);
            s.de = de;
            s.user = Field::new("ada");
            s.pass = Field { hidden: true, ..Field::new("secret") };
            s.again = Field { hidden: true, ..Field::new("secret") };
            let mut c = Canvas::new(780, 540);
            let mut shots: Vec<(String, usize, bool)> = (0..7).map(|i| (format!("{}", i), i, false)).collect();
            shots.push(("1p".into(), 1, true));
            for (name, step, parts) in shots {
                s.step = step;
                s.parts_page = parts;
                if parts {
                    s.place = s.plan.as_ref().unwrap().places.len() - 1;
                    s.choose_disk(0);
                    s.choose_row(1);
                }
                if step == 5 {
                    s.progress = (42, "Copying files... (1210 of 2890 MB)".into());
                }
                if step == 6 {
                    s.done = Some(Ok(()));
                }
                s.draw(&mut c, Rect::new(0, 0, 780, 540), &crate::look::LOOKS[0]);
                crate::png::save(&std::path::Path::new(&dir).join(format!("setup{}{}.png", if de { "-de-" } else { "" }, name)), &c.px, 780, 540).unwrap();
            }
        }
    }

    #[test]
    fn not_on_the_live_system() {
        let mut s = Setup::with_plan("fail\tnot running from the live medium\n");
        let mut c = Canvas::new(780, 540);
        s.draw(&mut c, Rect::new(0, 0, 780, 540), &crate::look::LOOKS[0]);
        assert!(s.spots.iter().any(|(_, i)| i == "close"));
    }
}
