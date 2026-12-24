//! Build a Game: draw somebody, put blocks where they belong, press Play. A
//! game is a few rooms of tiles in a text file (~/Documents/Games/*.kbgame), so
//! it can be sent to friends.
use crate::apps::{answered, asking, draw_tools, tool_at, Asking};
use crate::gfx::{mix, text_width, Canvas, Color, Rect};
use crate::keys::{Key, Sym, CTRL, SHIFT};
use crate::look::{home, Look};
use crate::natives::{button, Ask, Mouse, Native};
use crate::voice;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const W: usize = 48;
pub const H: usize = 12;
/// Tiles seen at once, and how large one is.
const VIEW: i32 = 20;
const T: i32 = 32;
const ROOMS: usize = 8;

/// What there is to build with: its letter, its name, what it does.
const TILES: [(u8, &str, &str); 16] = [
    (b'#', "Ground", "To stand on"),
    (b'=', "Bricks", "To stand on, too"),
    (b'-', "Plank", "Jump up through it"),
    (b'%', "Crumbly", "Breaks when you stand on it"),
    (b'o', "Coin", "Collect them"),
    (b'^', "Spikes", "Ouch"),
    (b'~', "Water", "Swim in it"),
    (b'H', "Ladder", "Up and down"),
    (b'J', "Spring", "Throws you up high"),
    (b'E', "Walker", "Goes to and fro. Jump on it"),
    (b'F', "Flyer", "Flies to and fro"),
    (b'K', "Key", "Opens the locks"),
    (b'L', "Lock", "Needs a key"),
    (b'+', "Heart", "One more life"),
    (b'P', "Start", "Here it begins (one a room)"),
    (b'D', "Door", "To the next room, or the end"),
];
const PAINTS: [Color; 16] = [0x1b1726, 0xffffff, 0xb9b6c6, 0x6c6880, 0xe0455a, 0xf08a3c, 0xffd35c, 0x5cb85c, 0x2f7d4a, 0x46c6d6, 0x3f6fe0, 0x9b7bf0, 0xe0609f, 0xa8683a, 0xf4e7c8, 0xf0b48c];
const SKIES: [(&str, [Color; 3]); 5] = [("Day", [0x5a9fe0, 0xa9d8f0, 0x5cb85c]), ("Dusk", [0x3a2358, 0xd65a5e, 0x4b2a5e]), ("Night", [0x0b1030, 0x24306a, 0x1c2a4a]), ("Cave", [0x17141f, 0x2b2436, 0x3a3044]), ("Snow", [0x8fb4e0, 0xe6f0fa, 0xf4f8ff])];
const PULLS: [&str; 3] = ["Floaty", "Normal", "Heavy"];

/// 16 x 16, '.' is nothing, the others are a paint (0 to f).
type Sprite = Vec<u8>;
fn robot() -> Sprite {
    [
        "................", ".......44.......", ".......22.......", "....22222222....", "...2222222222...", "...2211221122...", "...2210221022...", "...2222222222...", "....22333322....", ".....222222.....",
        "...aaaaaaaaaa...", "..2.aa6666aa.2..", "..2.aaaaaaaa.2..", "....aaaaaaaa....", "....33....33....", "...333....333...",
    ].concat().into_bytes()
}
/// A pet as the hero: its picture with the nearest paints.
fn from_pet(i: usize) -> Sprite {
    let mut c = Canvas::new(16, 16);
    c.fill(c.all(), 0xff00ff);
    crate::pets::picture(&mut c, 0, 4, 1, &crate::pets::KINDS[i], 0, 0, true);
    c.px.iter().map(|p| {
        if *p == 0xff00ff {
            return b'.';
        }
        let far = |q: Color| [16, 8, 0].iter().map(|s| ((*p >> s & 255) as i32 - (q >> s & 255) as i32).pow(2)).sum::<i32>();
        let k = (0..16).min_by_key(|k| far(PAINTS[*k])).unwrap_or(0);
        b"0123456789abcdef"[k]
    }).collect()
}
fn draw_sprite(c: &mut Canvas, x: i32, y: i32, n: i32, s: &Sprite, right: bool) {
    for (i, ch) in s.iter().enumerate() {
        if let Some(p) = (*ch as char).to_digit(16) {
            let col = if right { i as i32 % 16 } else { 15 - i as i32 % 16 };
            c.fill(Rect::new(x + col * n, y + i as i32 / 16 * n, n, n), PAINTS[p as usize]);
        }
    }
}

pub type Room = Vec<u8>;
#[derive(Clone, PartialEq, Debug)]
pub struct Game {
    name: String,
    hero: Sprite,
    sky: usize,
    pull: usize,
    rooms: Vec<Room>,
}

fn blank() -> Room {
    let mut r = vec![b'.'; W * H];
    r[W * (H - 1)..].fill(b'#');
    r[W * (H - 2) + 2] = b'P';
    r[W * (H - 2) + W - 3] = b'D';
    r
}
impl Game {
    fn new(name: &str) -> Game {
        Game { name: name.into(), hero: robot(), sky: 0, pull: 1, rooms: vec![blank()] }
    }
    fn text(&self) -> String {
        let mut t = format!("Megabyte game 1\nname {}\nsky {}\npull {}\nhero\n", self.name, self.sky, self.pull);
        let mut rows = |v: &[u8], w: usize| v.chunks(w).for_each(|l| { t.push_str(&String::from_utf8_lossy(l)); t.push('\n'); });
        rows(&self.hero, 16);
        for r in &self.rooms {
            rows(b"room", 4);
            rows(r, W);
        }
        t
    }
    /// From a file, which may come from anybody: only what is known is taken.
    fn read(t: &str) -> Option<Game> {
        let mut l = t.lines();
        if !l.next()?.starts_with("Megabyte game") {
            return None;
        }
        let mut g = Game { name: "Game".into(), hero: vec![], sky: 0, pull: 1, rooms: vec![] };
        let grid = |l: &mut std::str::Lines, w: usize, h: usize, ok: &dyn Fn(u8) -> bool| -> Vec<u8> {
            (0..h).flat_map(|_| {
                let mut v = l.next().unwrap_or("").as_bytes().to_vec();
                v.resize(w, b'.');
                v
            }).map(|b| if ok(b) { b } else { b'.' }).collect()
        };
        while let Some(x) = l.next() {
            match x.split_once(' ').unwrap_or((x, "")) {
                ("name", n) => g.name = n.chars().filter(|c| !c.is_control() && *c != '/').take(40).collect(),
                ("sky", n) => g.sky = n.parse::<usize>().unwrap_or(0).min(SKIES.len() - 1),
                ("pull", n) => g.pull = n.parse::<usize>().unwrap_or(1).min(2),
                ("hero", _) => g.hero = grid(&mut l, 16, 16, &|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                ("room", _) if g.rooms.len() < ROOMS => g.rooms.push(grid(&mut l, W, H, &|b| TILES.iter().any(|k| k.0 == b))),
                _ => {}
            }
        }
        if g.hero.len() != 256 {
            g.hero = robot();
        }
        (!g.rooms.is_empty()).then_some(g)
    }
}
/// Two to begin with.
fn examples() -> Vec<Game> {
    let room = |rows: [&str; H]| -> Room { rows.iter().flat_map(|r| { let mut v = r.as_bytes().to_vec(); v.resize(W, b'.'); v }).collect() };
    let mut a = Game::new("First steps");
    a.hero = from_pet(0);
    a.rooms = vec![
        room([
            "................................................",
            "................................................",
            "................................................",
            "...................o.o.o........................",
            "................................................",
            "..................-------.............ooo.......",
            "........o.o....................o.....=====......",
            "......................................H.........",
            "......=====...===.............===.....H.........",
            "......................................H.........",
            "..P.......o......E.....^^...o.....J...H..oo..D..",
            "################..##############################",
        ]),
        room([
            "................................................",
            ".........K......................................",
            "........===.....................o...............",
            "...............o.......F........................",
            "......%%......====............=====.......#####.",
            "..........................................L...D.",
            "...===............................%%%%....L.####",
            "................===.......................######",
            "......o.o.......................................",
            ".....=====....o......+.......====......===......",
            "..P..........===....===.E.......................",
            "########~~~~~~~~~~~~##########^^^^^^############",
        ]),
    ];
    let mut b = Game::new("Moon cave");
    (b.sky, b.pull) = (3, 0);
    b.rooms = vec![room([
        "################################################",
        "#..............................................#",
        "#...o..............F...........................#",
        "#..===........................o......F.........#",
        "#.............o............=======.............#",
        "#........%%%....................................",
        "#...................===..................o.....#",
        "#..............................===......=====..#",
        "#.....===......o...............................#",
        "#..............===......E.....................D#",
        "#..P..........................J......^^......===",
        "#########^^^^#################################.#",
    ])];
    b.rooms[0][5 * W + W - 1] = b'#';
    b.rooms[0][11 * W + W - 2] = b'#';
    vec![a, b]
}
fn folder() -> PathBuf {
    home().join("Documents/Games")
}

// --- playing ---------------------------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    On,
    Hurt,
    Next,
    Won,
    Lost,
}
struct Foe {
    x: f32,
    y: f32,
    way: f32,
    flies: bool,
    flat: f32,
}
#[derive(Default, Clone, Copy, Debug)]
struct Held {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
    jump: bool,
}
/// A room while it is played. Places are in tiles; one step is a 60th of a second.
struct Run {
    room: Room,
    n: usize,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    right: bool,
    ground: bool,
    /// Steps since it stood last, and since jump was pressed.
    since: (u32, u32),
    foes: Vec<Foe>,
    crumbs: Vec<(usize, u32)>,
    keys: u32,
    coins: u32,
    all: u32,
    hearts: u32,
    steps: u64,
    /// After it was hurt nothing hurts for a while.
    safe: u32,
    start: (f32, f32),
    pull: f32,
    sounds: Vec<&'static str>,
}
/// The hero is a little smaller than a tile.
const BODY: (f32, f32) = (0.62, 0.86);

impl Run {
    fn new(g: &Game, n: usize, coins: u32, hearts: u32) -> Run {
        let mut room = g.rooms[n].clone();
        let mut foes = vec![];
        let mut start = (1.0, 1.0);
        for i in 0..room.len() {
            let (x, y) = ((i % W) as f32, (i / W) as f32);
            match room[i] {
                b'P' => { start = (x + 0.19, y + 1.0 - BODY.1); room[i] = b'.'; }
                b'E' | b'F' => { foes.push(Foe { x, y, way: -1.0, flies: room[i] == b'F', flat: 0.0 }); room[i] = b'.'; }
                _ => {}
            }
        }
        let all = room.iter().filter(|t| **t == b'o').count() as u32;
        Run { room, n, x: start.0, y: start.1, vx: 0.0, vy: 0.0, right: true, ground: false, since: (99, 99), foes, crumbs: vec![], keys: 0, coins, all: coins + all, hearts, steps: 0, safe: 0, start, pull: [0.62, 1.0, 1.35][g.pull], sounds: vec![] }
    }
    fn tile(&self, x: i32, y: i32) -> u8 {
        if x < 0 || x >= W as i32 { b'#' } else if y < 0 || y >= H as i32 { b'.' } else { self.room[y as usize * W + x as usize] }
    }
    fn hard(&self, x: i32, y: i32) -> bool {
        matches!(self.tile(x, y), b'#' | b'=' | b'%' | b'L' | b'J')
    }
    /// The tiles the body is on.
    fn under(&self) -> impl Iterator<Item = (i32, i32)> {
        let (x0, x1) = (self.x.floor() as i32, (self.x + BODY.0 - 0.001).floor() as i32);
        let (y0, y1) = (self.y.floor() as i32, (self.y + BODY.1 - 0.001).floor() as i32);
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)))
    }
    fn stuck(&self) -> bool {
        let v: Vec<_> = self.under().collect();
        v.into_iter().any(|(x, y)| self.hard(x, y))
    }
    fn press_jump(&mut self) {
        self.since.1 = 0;
    }
    fn step(&mut self, k: &Held) -> Way {
        self.steps += 1;
        self.safe = self.safe.saturating_sub(1);
        self.since = (self.since.0 + 1, self.since.1 + 1);
        let here = self.tile((self.x + BODY.0 / 2.0) as i32, (self.y + BODY.1 / 2.0) as i32);
        let feet = self.tile((self.x + BODY.0 / 2.0) as i32, (self.y + BODY.1 - 0.02) as i32);
        let wet = here == b'~';
        let ladder = here == b'H' || feet == b'H';
        // to and fro
        let want = (k.right as i32 - k.left as i32) as f32 * if wet { 0.055 } else { 0.105 };
        self.vx += (want - self.vx) * if self.ground { 0.25 } else { 0.13 };
        if want != 0.0 {
            self.right = want > 0.0;
        }
        // up and down
        if ladder && (k.up || k.down) {
            self.vy = if k.up { -0.075 } else { 0.075 };
        } else if ladder && !k.jump && self.vy >= 0.0 {
            self.vy = 0.0;
        } else {
            self.vy = (self.vy + if wet { 0.004 } else { 0.0125 * self.pull }).min(if wet { 0.05 } else { 0.32 });
        }
        if self.ground || ladder {
            self.since.0 = 0;
        }
        if self.since.1 < 8 && (self.since.0 < 7 || wet) {
            self.vy = if wet { -0.11 } else { -0.262 * self.pull.sqrt() };
            self.since = (99, 99);
            self.sounds.push("step");
        }
        // (let go early: a small jump)
        if !k.jump && !k.up && self.vy < -0.12 && self.since.0 > 90 && !wet && self.vy > -0.3 {
            self.vy *= 0.86;
        }
        self.x += self.vx;
        if self.stuck() {
            self.x = if self.vx > 0.0 { (self.x + BODY.0).floor() - BODY.0 - 0.001 } else { self.x.floor() + 1.0 };
            self.vx = 0.0;
        }
        let before = self.y + BODY.1;
        self.y += self.vy;
        self.ground = false;
        if self.stuck() {
            if self.vy > 0.0 {
                self.y = (self.y + BODY.1).floor() - BODY.1 - 0.001;
                self.ground = true;
            } else {
                self.y = self.y.floor() + 1.0;
            }
            self.vy = 0.0;
        }
        // planks hold only what comes from above, and ladders at their top
        let (x0, x1, fy) = (self.x.floor() as i32, (self.x + BODY.0 - 0.001).floor() as i32, (self.y + BODY.1).floor());
        let holds = |s: &Run, x: i32| s.tile(x, fy as i32) == b'-' || s.tile(x, fy as i32) == b'H' && s.tile(x, fy as i32 - 1) != b'H';
        if self.vy >= 0.0 && !k.down && before <= fy + 0.002 && (x0..=x1).any(|x| holds(self, x)) {
            self.y = fy - BODY.1 - 0.001;
            self.vy = 0.0;
            self.ground = true;
        }
        // what it stands on
        if self.ground {
            let y = (self.y + BODY.1 + 0.05).floor() as i32;
            for x in x0..=x1 {
                let i = y as usize * W + x.clamp(0, W as i32 - 1) as usize;
                match self.tile(x, y) {
                    b'J' if (self.x + BODY.0 / 2.0 - x as f32 - 0.5).abs() < 0.6 => {
                        self.vy = -0.4 * self.pull.sqrt();
                        self.ground = false;
                        self.since = (99, 99);
                        self.sounds.push("ball");
                    }
                    b'%' if !self.crumbs.iter().any(|c| c.0 == i) => self.crumbs.push((i, 28)),
                    _ => {}
                }
            }
        }
        for c in self.crumbs.iter_mut() {
            c.1 = c.1.saturating_sub(1);
        }
        for (i, _) in self.crumbs.iter().filter(|c| c.1 == 0) {
            self.room[*i] = b'.';
        }
        self.crumbs.retain(|c| c.1 > 0);
        // locks open from the side, with a key
        for dx in [-0.08, BODY.0 + 0.08] {
            let (x, y) = ((self.x + dx).floor() as i32, (self.y + BODY.1 / 2.0).floor() as i32);
            if self.tile(x, y) == b'L' && self.keys > 0 {
                self.keys -= 1;
                // (a whole door of them)
                for d in [-1, 1] {
                    let mut k = y;
                    while self.tile(x, k) == b'L' || k == y {
                        self.room[k as usize * W + x as usize] = b'.';
                        k += d;
                    }
                }
                self.sounds.push("wood");
            }
        }
        // what lies about
        let v: Vec<_> = self.under().collect();
        let mut ouch = false;
        for (x, y) in v {
            let t = self.tile(x, y);
            let i = || y as usize * W + x as usize;
            match t {
                b'o' => { self.coins += 1; let i = i(); self.room[i] = b'.'; self.sounds.push("coin"); }
                b'K' => { self.keys += 1; let i = i(); self.room[i] = b'.'; self.sounds.push("coin"); }
                b'+' => { self.hearts += 1; let i = i(); self.room[i] = b'.'; self.sounds.push("coin"); }
                b'^' if self.y + BODY.1 > y as f32 + 0.45 => ouch = true,
                b'D' if (self.x + BODY.0 / 2.0 - x as f32 - 0.5).abs() < 0.35 => return Way::Next,
                _ => {}
            }
        }
        // the others
        let room = &self.room;
        let hard = |x: i32, y: i32| x < 0 || x >= W as i32 || (0..H as i32).contains(&y) && matches!(room[y as usize * W + x as usize], b'#' | b'=' | b'%' | b'L' | b'J' | b'^');
        let floor = |x: i32, y: i32| hard(x, y) || (0..H as i32).contains(&y) && room[y as usize * W + x.clamp(0, W as i32 - 1) as usize] == b'-';
        for f in self.foes.iter_mut().filter(|f| f.flat == 0.0) {
            f.x += f.way * if f.flies { 0.04 } else { 0.025 };
            let ahead = if f.way < 0.0 { f.x.floor() as i32 } else { (f.x + 0.99).floor() as i32 };
            if hard(ahead, f.y as i32) || !f.flies && !floor(ahead, f.y as i32 + 1) {
                f.way = -f.way;
            }
            let (dx, dy) = (self.x + BODY.0 / 2.0 - f.x - 0.5, self.y + BODY.1 / 2.0 - f.y - 0.55);
            if dx.abs() < 0.68 && dy.abs() < 0.75 {
                if self.vy > 0.02 && dy < -0.2 {
                    f.flat = 1.0;
                    self.vy = -0.2;
                    self.sounds.push("ball");
                } else {
                    ouch = true;
                }
            }
        }
        self.foes.iter_mut().filter(|f| f.flat > 0.0).for_each(|f| f.flat += 1.0);
        self.foes.retain(|f| f.flat < 25.0);
        if self.y > H as f32 + 1.0 || ouch && self.safe == 0 {
            self.hearts = self.hearts.saturating_sub(1);
            self.sounds.push("land");
            if self.hearts == 0 {
                return Way::Lost;
            }
            if self.y > H as f32 + 1.0 || self.tile((self.x + BODY.0 / 2.0) as i32, (self.y + BODY.1 - 0.1) as i32) == b'^' {
                (self.x, self.y) = self.start;
                (self.vx, self.vy) = (0.0, 0.0);
            } else {
                self.vy = -0.16;
            }
            self.safe = 90;
            return Way::Hurt;
        }
        Way::On
    }
}

// --- the window ----------------------------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Build,
    Hero,
    Play,
}
pub struct Maker {
    game: Game,
    path: Option<PathBuf>,
    tab: Tab,
    room: usize,
    left: i32,
    tile: usize,
    paint: u8,
    undo: Vec<Game>,
    down: u8,
    run: Option<Run>,
    held: Held,
    /// What stands over the picture: it ended, or it has not begun.
    over: Option<Way>,
    last: Instant,
    rest: f32,
    cur: (i32, i32),
    typed: bool,
    said: String,
    ask: Option<Asking>,
    asks: Vec<Ask>,
}
const TOOLS: [&str; 7] = ["Build", "Hero", "Play", "", "New…", "Open…", "Undo"];
const TOP: i32 = 44;
const PAD: i32 = 150;

impl Maker {
    pub fn new(path: Option<&Path>) -> Maker {
        // the examples lie next to one's own
        if !folder().exists() && std::fs::create_dir_all(folder()).is_ok() {
            for g in examples() {
                let _ = std::fs::write(folder().join(format!("{}.kbgame", g.name)), g.text());
            }
        }
        let mut m = Maker { game: examples().remove(0), path: None, tab: Tab::Build, room: 0, left: 0, tile: 0, paint: b'4', undo: vec![], down: 0, run: None, held: Held::default(), over: None, last: Instant::now(), rest: 0.0, cur: (4, 8), typed: false, said: String::new(), ask: None, asks: vec![] };
        let first = path.map(Path::to_path_buf).unwrap_or_else(|| folder().join("First steps.kbgame"));
        m.load(&first);
        if path.is_some() {
            m.show(Tab::Play);
        }
        m
    }
    fn load(&mut self, p: &Path) {
        let small = std::fs::metadata(p).is_ok_and(|m| m.len() < 1 << 20);
        match std::fs::read_to_string(p).ok().filter(|_| small).and_then(|t| Game::read(&t)) {
            Some(g) => {
                (self.game, self.path, self.room, self.left) = (g, Some(p.to_path_buf()), 0, 0);
                self.undo.clear();
                self.said.clear();
                self.show(Tab::Build);
            }
            None => self.said = "That is not a game I can read.".into(),
        }
    }
    fn save(&mut self) {
        let p = self.path.clone().unwrap_or_else(|| crate::phone::unused(&folder(), &format!("{}.kbgame", crate::phone::tidy(&self.game.name))));
        let _ = p.parent().map(std::fs::create_dir_all);
        let new = p.with_extension("new");
        if std::fs::write(&new, self.game.text()).and_then(|_| std::fs::rename(&new, &p)).is_err() {
            self.said = "The game cannot be saved.".into();
        }
        self.path = Some(p);
    }
    fn show(&mut self, t: Tab) {
        self.tab = t;
        self.held = Held::default();
        self.over = None;
        self.run = None;
        if t == Tab::Play {
            if self.game.rooms.iter().any(|r| !r.contains(&b'P')) {
                self.said = "Every room needs a Start. Put one there.".into();
                self.room = self.game.rooms.iter().position(|r| !r.contains(&b'P')).unwrap_or(0);
                self.tab = Tab::Build;
                return;
            }
            self.said.clear();
            // (from the room that is being built)
            self.run = Some(Run::new(&self.game, self.room, 0, 3));
            self.last = Instant::now();
        }
    }
    /// Remember how it was, once for every stroke.
    fn before(&mut self) {
        if self.undo.last() != Some(&self.game) {
            self.undo.push(self.game.clone());
            if self.undo.len() > 60 {
                self.undo.remove(0);
            }
        }
    }
    fn back(&mut self) {
        if let Some(g) = self.undo.pop() {
            self.game = g;
            self.room = self.room.min(self.game.rooms.len() - 1);
            self.save();
        }
    }
    fn put(&mut self, x: i32, y: i32, t: u8) {
        if !(0..W as i32).contains(&x) || !(0..H as i32).contains(&y) {
            return;
        }
        let r = &mut self.game.rooms[self.room];
        if t == b'P' {
            r.iter_mut().filter(|k| **k == b'P').for_each(|k| *k = b'.');
        }
        r[y as usize * W + x as usize] = t;
        self.said.clear();
    }
    fn tool(&mut self, i: usize) {
        match i {
            0 => self.show(Tab::Build),
            1 => self.show(Tab::Hero),
            2 => self.show(Tab::Play),
            4 => self.ask = asking("new", &["--title", "A new game", "--inputbox", "What is it called?", "9", "50", ""]),
            5 => self.ask = asking("open", &["--title", "Open a game", "--fselect", &format!("{}/", folder().display()), "12", "60"]),
            6 => self.back(),
            _ => {}
        }
    }
    fn done(&mut self) {
        match answered(&mut self.ask) {
            Some(("new", 0, t)) => {
                let name: String = t.trim().chars().filter(|c| !c.is_control() && *c != '/').take(40).collect();
                self.game = Game::new(if name.is_empty() { "My game" } else { &name });
                (self.path, self.room, self.left) = (None, 0, 0);
                self.undo.clear();
                self.save();
                self.show(Tab::Build);
            }
            Some(("open", 0, t)) => self.load(Path::new(t.trim())),
            _ => {}
        }
    }
    fn field(r: Rect) -> Rect {
        Rect::new(r.x + PAD, r.y + TOP, VIEW * T, H as i32 * T)
    }
    fn tile_box(i: usize, r: Rect) -> Rect {
        Rect::new(r.x + 10 + (i as i32 % 3) * 44, r.y + TOP + i as i32 / 3 * 44, 40, 40)
    }
    fn room_box(i: usize, r: Rect) -> Rect {
        Rect::new(r.x + PAD + i as i32 * 40, r.y + TOP + H as i32 * T + 26, 36, 30)
    }
    fn pixel(r: Rect) -> Rect {
        Rect::new(r.x + 24, r.y + TOP + 6, 16 * 24, 16 * 24)
    }
    fn paint_box(i: usize, r: Rect) -> Rect {
        Rect::new(r.x + 430 + (i as i32 % 6) * 38, r.y + TOP + 6 + i as i32 / 6 * 38, 34, 34)
    }
    fn hero_box(i: usize, r: Rect) -> Rect {
        Rect::new(r.x + 430 + (i as i32 % 5) * 60, r.y + TOP + 170 + i as i32 / 5 * 60, 54, 54)
    }
    fn sky_box(i: usize, r: Rect) -> Rect {
        Rect::new(r.x + 430 + i as i32 * 64, r.y + TOP + 316, 60, 30)
    }
    fn pull_box(i: usize, r: Rect) -> Rect {
        Rect::new(r.x + 430 + i as i32 * 86, r.y + TOP + 376, 80, 30)
    }

    fn sky(&self, c: &mut Canvas, f: Rect, left: f32) {
        let [a, b, hill] = SKIES[self.game.sky].1;
        for y in 0..f.h / 4 {
            c.fill(Rect::new(f.x, f.y + y * 4, f.w, 4), mix(a, b, (y * 4 * 256 / f.h) as u32));
        }
        if matches!(self.game.sky, 1..=3) {
            for i in 0..40 {
                let (x, y) = (crate::look::hash(i, 3) as i32 % f.w, crate::look::hash(i, 4) as i32 % (f.h / 2));
                c.fill(Rect::new(f.x + x.abs() & !1, f.y + y.abs() & !1, 2, 2), mix(b, 0xffffff, 150));
            }
        }
        for x in (0..f.w).step_by(4) {
            let u = (x as f32 + left * 10.0) / 90.0;
            let h = ((u.sin() + (u * 2.3).sin() * 0.5 + 1.6) * 34.0) as i32;
            c.fill(Rect::new(f.x + x, f.bottom() - h, 4, h), mix(b, hill, 150));
        }
    }
    fn block(&self, c: &mut Canvas, x: i32, y: i32, t: u8, over: u8, time: u64) {
        let snow = self.game.sky == 4;
        let p = |c: &mut Canvas, a: i32, b: i32, w: i32, h: i32, k: Color| c.fill(Rect::new(x + a * 2, y + b * 2, w * 2, h * 2), k);
        let bob = ((time / 14) % 2) as i32;
        match t {
            b'#' => {
                let (earth, dark) = [(0x9a6238, 0x7a4a2a), (0x6a4468, 0x523352), (0x4a5078, 0x383d60), (0x5c5468, 0x463f52), (0x8aa0c0, 0x7088aa)][self.game.sky];
                p(c, 0, 0, 16, 16, earth);
                for (a, b) in [(3, 7), (11, 5), (7, 12), (13, 13), (1, 13)] {
                    p(c, a, b, 2, 2, dark);
                }
                if over != b'#' {
                    let g = [0x5cb85c, 0x8a5a9a, 0x5a78a8, 0x7a7088, 0xffffff][self.game.sky];
                    p(c, 0, 0, 16, 4, g);
                    p(c, 0, 0, 16, 1, mix(g, 0xffffff, 90));
                    for a in [2, 7, 12] {
                        p(c, a, 4, 2, 1, g);
                    }
                }
            }
            b'=' => {
                p(c, 0, 0, 16, 16, 0x7a3a34);
                for (a, b, w) in [(0, 0, 7), (8, 0, 8), (0, 5, 3), (4, 5, 8), (13, 5, 3), (0, 10, 7), (8, 10, 8)] {
                    p(c, a, b, w, 4, 0xc0584a);
                    p(c, a, b, w, 1, 0xdc7a68);
                }
            }
            b'-' => { p(c, 0, 0, 16, 4, 0xc98a4b); p(c, 0, 0, 16, 1, 0xe6b070); p(c, 2, 4, 2, 3, 0x7a4a2a); p(c, 12, 4, 2, 3, 0x7a4a2a); }
            b'%' => { p(c, 0, 0, 16, 9, 0xb9a88a); p(c, 0, 0, 16, 1, 0xe0d2b4); for (a, b, h) in [(4, 1, 4), (9, 3, 5), (12, 0, 3), (6, 5, 4)] { p(c, a, b, 1, h, 0x6f6248); } }
            b'o' => { let w = [6, 6, 4, 2, 4, 6][(time / 7 % 6) as usize]; p(c, 8 - w / 2 - 1, 4, w + 2, 9, 0x8a5a10); p(c, 8 - w / 2, 4, w, 8, 0xffd35c); p(c, 8 - w / 2, 4, 1, 8, 0xfff0b0); }
            b'^' => for a in [0, 5, 10] { for k in 0..5 { p(c, a + k / 2, 15 - 2 * k, 5 - k, 2, if k > 2 { 0xffffff } else { 0xb9b6c6 }); } },
            b'~' => {
                c.shade(Rect::new(x, y, T, T), 0x2f6fd0, 150);
                if over != b'~' {
                    for a in 0..4 { p(c, a * 4 + (time / 16 % 4) as i32 - 2, 0, 2, 1, 0xd8f0ff); }
                }
            }
            b'H' => { p(c, 2, 0, 2, 16, 0xa8683a); p(c, 12, 0, 2, 16, 0xa8683a); for b in [2, 7, 12] { p(c, 2, b, 12, 2, 0xd8a070); } }
            b'J' => { p(c, 1, 5, 14, 3, 0xe0455a); p(c, 1, 5, 14, 1, 0xff8a98); for b in [9, 11, 13] { p(c, 4 + b % 4 / 2, b, 7, 1, 0xb9b6c6); } p(c, 2, 14, 12, 2, 0x6c6880); }
            b'E' => { p(c, 2, 5, 12, 9, 0x6a2a6a); p(c, 3, 4, 10, 9, 0xb0509f); p(c, 4, 7, 3, 3, 0xffffff); p(c, 9, 7, 3, 3, 0xffffff); p(c, 4 + bob, 8, 2, 2, 0x1b1726); p(c, 9 + bob, 8, 2, 2, 0x1b1726); p(c, 3 + bob, 14, 4, 2, 0x4a1a4a); p(c, 10 - bob, 14, 4, 2, 0x4a1a4a); }
            b'F' => { p(c, 4, 6, 8, 6, 0x3a3a5a); p(c, 5, 7, 6, 4, 0x6a6aa8); p(c, 5, 7, 2, 2, 0xffd35c); p(c, 9, 7, 2, 2, 0xffd35c); let u = 3 + bob * 4; p(c, 0, u, 4, 4, 0x3a3a5a); p(c, 12, u, 4, 4, 0x3a3a5a); }
            b'K' => { p(c, 3, 5 + bob, 5, 5, 0xffd35c); p(c, 5, 7 + bob, 1, 1, 0x5a3a10); p(c, 8, 7 + bob, 6, 2, 0xffd35c); p(c, 11, 9 + bob, 1, 2, 0xffd35c); p(c, 13, 9 + bob, 1, 2, 0xffd35c); }
            b'L' => { p(c, 0, 0, 16, 16, 0x6c6880); p(c, 1, 1, 14, 14, 0xb9b6c6); p(c, 6, 5, 4, 4, 0x1b1726); p(c, 7, 9, 2, 4, 0x1b1726); }
            b'+' => for (a, b, w) in [(3, 4, 4), (9, 4, 4), (2, 5, 12), (2, 6, 12), (2, 7, 12), (3, 8, 10), (4, 9, 8), (5, 10, 6), (6, 11, 4), (7, 12, 2)] { p(c, a, b + bob, w, 1, 0xf0506a); },
            b'P' => { p(c, 4, 1, 1, 15, 0x6c6880); for k in 0..4 { p(c, 5, 2 + k, 9 - 2 * k, 1, 0x5cb85c); p(c, 5, 8 - k, 9 - 2 * k, 1, 0x5cb85c); } p(c, 2, 15, 6, 1, 0x6c6880); }
            b'D' => { p(c, 1, 0, 14, 16, 0x5a3420); p(c, 3, 2, 10, 14, 0xa8683a); p(c, 3, 2, 10, 1, 0xd09060); p(c, 7, 2, 2, 14, 0x8a5430); p(c, 10, 9, 2, 2, 0xffd35c); }
            _ => {}
        }
        if snow && matches!(t, b'=' | b'-') && over == b'.' {
            p(c, 0, 0, 16, 2, 0xffffff);
        }
    }
    fn draw_room(&self, c: &mut Canvas, f: Rect, room: &Room, left: f32, time: u64) {
        let old = c.push_clip(f);
        self.sky(c, f, left);
        for y in 0..H as i32 {
            for x in left as i32..=(left as i32 + VIEW).min(W as i32 - 1) {
                let t = room[y as usize * W + x as usize];
                let over = if y > 0 { room[(y as usize - 1) * W + x as usize] } else { t };
                self.block(c, f.x + ((x as f32 - left) * T as f32) as i32, f.y + y * T, t, over, time);
            }
        }
        c.set_clip(old);
    }
    fn left_of(run: &Run) -> f32 {
        (run.x - VIEW as f32 / 2.0 + 0.3).clamp(0.0, (W as i32 - VIEW) as f32)
    }
    fn hold(&mut self, s: Sym, on: bool) -> bool {
        let k = &mut self.held;
        match s {
            Sym::Left | Sym::Char('a' | 'A') => k.left = on,
            Sym::Right | Sym::Char('d' | 'D') => k.right = on,
            Sym::Up | Sym::Char('w' | 'W' | ' ') => {
                if on && !k.jump {
                    if let Some(r) = &mut self.run {
                        // (up a ladder is not a jump)
                        let on_ladder = s != Sym::Char(' ') && r.tile((r.x + 0.3) as i32, (r.y + 0.7) as i32) == b'H';
                        if !on_ladder {
                            r.press_jump();
                        }
                    }
                }
                k.jump = on;
                if s != Sym::Char(' ') {
                    k.up = on;
                }
            }
            Sym::Down | Sym::Char('s' | 'S') => k.down = on,
            Sym::None if !on => *k = Held::default(),
            _ => return false,
        }
        true
    }
    fn went(&mut self, w: Way) {
        let Some(r) = &self.run else { return };
        match w {
            Way::Next if r.n + 1 < self.game.rooms.len() => {
                let (n, coins, hearts) = (r.n + 1, r.coins, r.hearts);
                self.run = Some(Run::new(&self.game, n, coins, hearts));
            }
            Way::Next => self.over = Some(Way::Won),
            Way::Lost => self.over = Some(Way::Lost),
            _ => {}
        }
    }
}

impl Native for Maker {
    fn title(&self) -> String {
        format!("Build a Game: {}", self.game.name)
    }
    fn size(&self) -> (i32, i32) {
        (PAD + VIEW * T + 12, TOP + H as i32 * T + 66)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        c.fill(r, l.panel);
        let tab = self.tab;
        draw_tools(c, r, &TOOLS, 6, l, |i| i == tab as usize && i < 3);
        let name = &self.game.name;
        c.text(r.right() - text_width(name) - 14, r.y + 14, name, l.dim);
        match self.tab {
            Tab::Build => {
                for (i, t) in TILES.iter().enumerate() {
                    let q = Maker::tile_box(i, r);
                    c.chip(q, if self.tile == i { l.accent } else { mix(l.panel, l.text, 40) });
                    c.chip_in(q, if self.tile == i { 3 } else { 1 }, 0x9fc8e8);
                    self.block(c, q.x + 4, q.y + 4, t.0, b'.', 0);
                }
                let q = Maker::tile_box(16, r);
                c.chip(q, if self.tile == 16 { l.accent } else { mix(l.panel, l.text, 40) });
                c.chip_in(q, if self.tile == 16 { 3 } else { 1 }, mix(l.panel, l.text, 14));
                c.text_center(q, "×", l.text);
                let (n, h) = TILES.get(self.tile).map_or(("Rubber", "Takes things away"), |t| (t.1, t.2));
                c.text(r.x + 12, r.y + TOP + 276, n, l.accent);
                for (i, t) in crate::gfx::wrap(h, PAD - 24).iter().enumerate() {
                    c.text(r.x + 12, r.y + TOP + 294 + 17 * i as i32, t, l.dim);
                }
                let f = Maker::field(r);
                self.draw_room(c, f, &self.game.rooms[self.room], self.left as f32, 0);
                for x in 1..VIEW {
                    c.shade(Rect::new(f.x + x * T, f.y, 1, f.h), 0xffffff, 26);
                }
                for y in 1..H as i32 {
                    c.shade(Rect::new(f.x, f.y + y * T, f.w, 1), 0xffffff, 26);
                }
                if self.typed && self.cur.0 >= self.left && self.cur.0 < self.left + VIEW {
                    c.frame(Rect::new(f.x + (self.cur.0 - self.left) * T, f.y + self.cur.1 * T, T, T), 3, l.accent);
                }
                // how much of the room one sees
                let bar = Rect::new(f.x, f.bottom() + 6, f.w, 10);
                c.fill(bar, mix(l.panel, l.text, 30));
                c.fill(Rect::new(bar.x + bar.w * self.left / W as i32, bar.y, bar.w * VIEW / W as i32, bar.h), l.accent);
                let n = self.game.rooms.len();
                for i in 0..n {
                    button(c, Maker::room_box(i, r), &(i + 1).to_string(), l, i == self.room);
                }
                if n < ROOMS {
                    button(c, Maker::room_box(n, r), "+", l, false);
                }
                let say = if self.said.is_empty() { "Left button puts, right button takes away. The wheel moves the room." } else { &self.said };
                let x = Maker::room_box((n + 1).min(ROOMS), r).x + 8;
                c.text_fit(x, r.y + TOP + H as i32 * T + 32, r.right() - x - 8, say, if self.said.is_empty() { l.dim } else { l.accent });
            }
            Tab::Hero => {
                let q = Maker::pixel(r);
                for y in 0..16 {
                    for x in 0..16 {
                        c.fill(Rect::new(q.x + x * 24, q.y + y * 24, 24, 24), if (x + y) % 2 == 0 { 0xe6e4ee } else { 0xd4d0de });
                    }
                }
                draw_sprite(c, q.x, q.y, 24, &self.game.hero, true);
                c.frame(q, 1, l.line);
                for i in 0..17 {
                    let k = Maker::paint_box(i, r);
                    let on = if i == 16 { self.paint == b'.' } else { self.paint == b"0123456789abcdef"[i] };
                    c.chip(k, if on { l.accent } else { l.line });
                    c.chip_in(k, if on { 4 } else { 1 }, if i == 16 { l.panel } else { PAINTS[i] });
                    if i == 16 {
                        c.text_center(k, "×", l.text);
                    }
                }
                let x = r.x + 430;
                c.text(x, r.y + TOP + 146, "Or begin with one of these", l.dim);
                for i in 0..9 {
                    let k = Maker::hero_box(i, r);
                    c.chip(k, mix(l.panel, l.text, 40));
                    c.chip_in(k, 1, 0x9fc8e8);
                    let s = if i == 8 { robot() } else { from_pet(i) };
                    draw_sprite(c, k.x + 3, k.y + 3, 3, &s, true);
                }
                c.text(x, r.y + TOP + 296, "The sky", l.dim);
                for (i, s) in SKIES.iter().enumerate() {
                    button(c, Maker::sky_box(i, r), s.0, l, i == self.game.sky);
                }
                c.text(x, r.y + TOP + 356, "How heavy everything is", l.dim);
                for (i, s) in PULLS.iter().enumerate() {
                    button(c, Maker::pull_box(i, r), s, l, i == self.game.pull);
                }
            }
            Tab::Play => {
                let Some(run) = &self.run else { return };
                let f = Rect::new(r.x + (r.w - VIEW * T) / 2, r.y + TOP, VIEW * T, H as i32 * T);
                let left = Maker::left_of(run);
                self.draw_room(c, f, &run.room, left, run.steps);
                let old = c.push_clip(f);
                let at = |x: f32, y: f32| (f.x + ((x - left) * T as f32) as i32, f.y + (y * T as f32) as i32);
                for k in &run.foes {
                    let (x, y) = at(k.x, k.y);
                    if k.flat > 0.0 {
                        c.fill(Rect::new(x + 2, y + T - 8, T - 4, 8), if k.flies { 0x3a3a5a } else { 0xb0509f });
                    } else {
                        self.block(c, x, y, if k.flies { b'F' } else { b'E' }, b'.', run.steps);
                    }
                }
                if run.safe / 5 % 2 == 0 {
                    let (x, y) = at(run.x - 0.19, run.y + BODY.1 - 1.0);
                    let hop = if run.ground && run.vx.abs() > 0.02 { (run.steps / 6 % 2) as i32 * 2 } else { 0 };
                    draw_sprite(c, x, y - hop, 2, &self.game.hero, run.right);
                }
                c.set_clip(old);
                let y = f.bottom() + 14;
                for i in 0..run.hearts.min(9) as i32 {
                    self.block(c, f.x + i * 30, y - 6, b'+', b'.', 0);
                }
                let t = format!("{} of {} coins", run.coins, run.all);
                self.block(c, f.x + 290, y - 6, b'o', b'.', 0);
                c.text(f.x + 326, y + 2, &t, l.text);
                for i in 0..run.keys.min(5) as i32 {
                    self.block(c, f.x + 450 + i * 26, y - 6, b'K', b'.', 0);
                }
                let t = format!("Room {} of {}", run.n + 1, self.game.rooms.len());
                c.text(f.right() - text_width(&t), y + 2, &t, l.dim);
                if let Some(w) = self.over {
                    c.shade(f, l.line, 120);
                    let k = Rect::new(f.x + f.w / 2 - 170, f.y + 110, 340, 150);
                    c.chip_line(k, mix(l.panel, l.text, 70), l.panel);
                    let (a, b) = if w == Way::Won { ("You did it!", format!("{} of {} coins, {} seconds", run.coins, run.all, run.steps / 60)) } else { ("Oh no!", "All hearts are gone.".into()) };
                    c.text_big(k.x + (k.w - 2 * text_width(a)) / 2, k.y + 22, a, l.accent, 2);
                    c.text_center(Rect::new(k.x, k.y + 64, k.w, 18), &b, l.text);
                    button(c, Rect::new(k.x + 90, k.y + 98, 160, 34), "Play again", l, true);
                }
            }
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
        if k.mods & CTRL != 0 {
            match k.sym {
                Sym::Char('z') if self.tab != Tab::Play => self.back(),
                Sym::Char('n') => self.tool(4),
                Sym::Char('o') => self.tool(5),
                Sym::Char('s') => self.save(),
                _ => return false,
            }
            return true;
        }
        match (self.tab, k.sym) {
            (_, Sym::F(5)) => self.show(if self.tab == Tab::Play { Tab::Build } else { Tab::Play }),
            (Tab::Play, Sym::Esc) => self.show(Tab::Build),
            (Tab::Play, Sym::Enter) if self.over.is_some() => self.again(),
            (Tab::Play, s) => return self.hold(s, true),
            (_, Sym::Esc) => self.asks.push(Ask::Close),
            (Tab::Build, Sym::Left | Sym::Right | Sym::Up | Sym::Down) => {
                self.typed = true;
                let (dx, dy) = match k.sym { Sym::Left => (-1, 0), Sym::Right => (1, 0), Sym::Up => (0, -1), _ => (0, 1) };
                self.cur = ((self.cur.0 + dx).clamp(0, W as i32 - 1), (self.cur.1 + dy).clamp(0, H as i32 - 1));
                self.left = self.left.clamp(self.cur.0 - VIEW + 1, self.cur.0).clamp(0, W as i32 - VIEW);
            }
            (Tab::Build, Sym::Tab) => self.tile = (self.tile + if k.mods & SHIFT != 0 { 16 } else { 1 }) % 17,
            (Tab::Build, Sym::Enter | Sym::Char(' ') | Sym::Delete) if self.typed => {
                self.before();
                let t = if k.sym == Sym::Delete { b'.' } else { TILES.get(self.tile).map_or(b'.', |t| t.0) };
                self.put(self.cur.0, self.cur.1, t);
                self.save();
            }
            _ => return false,
        }
        true
    }
    fn released(&mut self, s: Sym) {
        self.hold(s, false);
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, r: Rect) -> bool {
        if let Some(a) = &mut self.ask {
            let used = a.form.mouse(m, x, y, r);
            self.done();
            return used;
        }
        let r = Rect::new(0, 0, r.w, r.h);
        let down = match m {
            Mouse::Down(b) => b,
            Mouse::Double => 1,
            Mouse::Up(_) => {
                if std::mem::take(&mut self.down) > 0 {
                    self.save();
                }
                return false;
            }
            Mouse::Wheel(n) if self.tab == Tab::Build => {
                self.left = (self.left + n.signum() * 2).clamp(0, W as i32 - VIEW);
                return true;
            }
            _ => 0,
        };
        if down == 1 {
            if let Some(i) = tool_at(&TOOLS, 6, x, y) {
                self.tool(i);
                return true;
            }
        }
        let b = if down > 0 { down } else { self.down };
        match self.tab {
            Tab::Build => {
                let f = Maker::field(r);
                if f.contains(x, y) && b > 0 {
                    if down > 0 {
                        self.before();
                        self.down = down;
                    }
                    let (tx, ty) = ((x - f.x) / T + self.left, (y - f.y) / T);
                    (self.cur, self.typed) = ((tx, ty), false);
                    self.put(tx, ty, if b == 1 { TILES.get(self.tile).map_or(b'.', |t| t.0) } else { b'.' });
                    return true;
                }
                let bar = Rect::new(f.x, f.bottom() + 2, f.w, 18);
                if bar.contains(x, y) && down == 1 {
                    self.left = ((x - bar.x) * W as i32 / bar.w - VIEW / 2).clamp(0, W as i32 - VIEW);
                    return true;
                }
                if down == 1 {
                    if let Some(i) = (0..17).find(|i| Maker::tile_box(*i, r).contains(x, y)) {
                        self.tile = i;
                        return true;
                    }
                }
                let n = self.game.rooms.len();
                if let Some(i) = (0..=n.min(ROOMS - 1)).find(|i| down > 0 && Maker::room_box(*i, r).contains(x, y)) {
                    if i == n {
                        self.before();
                        self.game.rooms.push(blank());
                        self.save();
                    } else if down == 3 && n > 1 {
                        self.asks.push(Ask::Menu(vec![(format!("Take room {} away", i + 1), format!("away {}", i))]));
                        return true;
                    }
                    (self.room, self.left) = (i, 0);
                    self.said.clear();
                    return true;
                }
            }
            Tab::Hero => {
                let q = Maker::pixel(r);
                if q.contains(x, y) && b > 0 {
                    if down > 0 {
                        self.before();
                        self.down = down;
                    }
                    self.game.hero[((y - q.y) / 24 * 16 + (x - q.x) / 24) as usize] = if b == 1 { self.paint } else { b'.' };
                    return true;
                }
                if down != 1 {
                    return false;
                }
                if let Some(i) = (0..17).find(|i| Maker::paint_box(*i, r).contains(x, y)) {
                    self.paint = if i == 16 { b'.' } else { b"0123456789abcdef"[i] };
                    return true;
                }
                self.before();
                if let Some(i) = (0..9).find(|i| Maker::hero_box(*i, r).contains(x, y)) {
                    self.game.hero = if i == 8 { robot() } else { from_pet(i) };
                } else if let Some(i) = (0..SKIES.len()).find(|i| Maker::sky_box(*i, r).contains(x, y)) {
                    self.game.sky = i;
                } else if let Some(i) = (0..3).find(|i| Maker::pull_box(*i, r).contains(x, y)) {
                    self.game.pull = i;
                } else {
                    self.undo.pop();
                    return false;
                }
                self.save();
                return true;
            }
            Tab::Play => {
                if down == 1 && self.over.is_some() {
                    self.again();
                    return true;
                }
            }
        }
        false
    }
    fn menu(&mut self, a: &str) {
        if let Some(i) = a.strip_prefix("away ").and_then(|n| n.parse::<usize>().ok()).filter(|i| *i < self.game.rooms.len() && self.game.rooms.len() > 1) {
            self.before();
            self.game.rooms.remove(i);
            self.room = self.room.min(self.game.rooms.len() - 1);
            self.save();
        }
    }
    fn tick(&mut self) -> bool {
        if self.ask.as_mut().is_some_and(|a| a.form.tick()) {
            return true;
        }
        if self.tab != Tab::Play || self.over.is_some() || self.ask.is_some() {
            return false;
        }
        self.rest += self.last.elapsed().as_secs_f32().min(0.1) * 60.0;
        self.last = Instant::now();
        let mut new = false;
        while self.rest >= 1.0 && self.over.is_none() {
            self.rest -= 1.0;
            new = true;
            let held = self.held;
            let Some(r) = &mut self.run else { break };
            let w = r.step(&held);
            // (one sound at a time is enough)
            if let Some(s) = r.sounds.drain(..).last() {
                voice::make_noise(s);
            }
            self.went(w);
        }
        new
    }
    fn lively(&self) -> bool {
        self.tab == Tab::Play && self.over.is_none()
    }
    fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }
    fn open(&mut self, p: &Path) -> bool {
        self.load(p);
        self.show(Tab::Play);
        true
    }
    fn shows(&self) -> Option<PathBuf> {
        self.path.clone()
    }
    fn dump(&self) -> String {
        format!("{} {:?} room {} of {} tile {} {} {}", self.game.name, self.tab, self.room + 1, self.game.rooms.len(), self.tile, self.said, self.run.as_ref().map_or(String::new(), |r| format!("at {:.1} {:.1} coins {} hearts {} {:?}", r.x, r.y, r.coins, r.hearts, self.over)))
    }
}
impl Maker {
    fn again(&mut self) {
        self.room = 0;
        self.show(Tab::Play);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn game(rows: &[&str]) -> Game {
        let mut g = Game::new("t");
        let mut r = vec![b'.'; W * H];
        for (y, l) in rows.iter().enumerate() {
            let y = H - rows.len() + y;
            r[y * W..y * W + l.len()].copy_from_slice(l.as_bytes());
        }
        g.rooms = vec![r];
        g
    }
    fn play(g: &Game, f: impl Fn(u64, &mut Run) -> Held, most: u64) -> (Run, Way) {
        let mut r = Run::new(g, 0, 0, 3);
        for i in 0..most {
            let k = f(i, &mut r);
            let w = r.step(&k);
            assert!(!r.stuck(), "in a wall at {} {}", r.x, r.y);
            if !matches!(w, Way::On | Way::Hurt) {
                return (r, w);
            }
        }
        (r, Way::On)
    }
    const RIGHT: Held = Held { left: false, right: true, up: false, down: false, jump: false };

    #[test]
    fn files_say_the_same_again() {
        for g in examples() {
            assert_eq!(Game::read(&g.text()), Some(g.clone()));
            assert!(g.rooms.iter().all(|r| r.len() == W * H && r.contains(&b'P') && r.contains(&b'D')));
        }
        // from somebody who means no good
        let g = Game::read(&format!("Megabyte game 1\nname ../../x\nsky 99\npull -3\nhero\n!!!\n{}room\n\u{1b}[31mQQ#\n", "\n".repeat(15))).unwrap();
        assert!(!g.name.contains('/') && g.sky < SKIES.len() && g.rooms[0].len() == W * H && g.hero.len() == 256);
        assert!(g.rooms[0].iter().all(|b| *b == b'.' || TILES.iter().any(|t| t.0 == *b)));
        assert!(Game::read("something else").is_none() && Game::read("Megabyte game 1\n").is_none());
        for i in 0..8 {
            assert!(from_pet(i).iter().filter(|c| **c != b'.').count() > 40);
        }
    }

    #[test]
    fn one_walks_collects_and_gets_to_the_door() {
        let g = game(&[".P..o..o....D..", "###############"]);
        let (r, w) = play(&g, |_, _| RIGHT, 600);
        assert_eq!((w, r.coins, r.hearts), (Way::Next, 2, 3));
    }

    #[test]
    fn walls_need_a_jump_and_spikes_hurt() {
        let g = game(&[".P...##...D", "###########"]);
        assert_eq!(play(&g, |_, _| RIGHT, 600).1, Way::On);
        let jump = |i: u64, r: &mut Run| { if i % 40 == 0 { r.press_jump(); } Held { jump: i % 40 < 25, ..RIGHT } };
        assert_eq!(play(&g, jump, 900).1, Way::Next);
        let g = game(&[".P...^^^^^^^^^^^...D", "####################"]);
        let (r, w) = play(&g, |_, _| RIGHT, 2000);
        assert!(w == Way::Lost && r.hearts == 0);
        // over the edge
        let g = game(&[".P.........", "###........"]);
        assert_eq!(play(&g, |_, _| RIGHT, 2000).1, Way::Lost);
    }

    #[test]
    fn ladders_springs_keys_and_planks_work() {
        let g = game(&["......D", "....H##", "....H..", ".P..H..", "#######"]);
        let climb = |_: u64, r: &mut Run| if r.y < 7.2 { RIGHT } else { Held { left: r.x > 4.3, right: r.x < 4.1, up: (4.0..4.4).contains(&r.x), ..Held::default() } };
        assert_eq!(play(&g, climb, 1500).1, Way::Next);
        let g = game(&[".........", ".........", ".........", ".........", ".P...J...", "#########"]);
        let mut top = 99.0f32;
        let mut r = Run::new(&g, 0, 0, 3);
        for _ in 0..200 {
            if (1.4..1.6).contains(&r.x) && r.ground { r.press_jump(); }
            r.step(&Held { jump: true, ..RIGHT });
            top = top.min(r.y);
        }
        assert!(top < 5.5, "{}", top);
        let g = game(&[".P.L..D", "#######"]);
        assert_eq!(play(&g, |_, _| RIGHT, 400).1, Way::On);
        let g = game(&[".P.K.L..D", "#########"]);
        assert_eq!(play(&g, |_, _| RIGHT, 600).1, Way::Next);
        // up through a plank, and it holds
        let g = game(&["........", ".---....", "..P.....", "########"]);
        let (r, _) = play(&g, |i, r| { if i == 30 { r.press_jump(); } Held { jump: true, ..Held::default() } }, 200);
        assert!(r.ground && (r.y + BODY.1 - 9.0).abs() < 0.01, "{}", r.y);
    }

    #[test]
    fn walkers_turn_round_and_can_be_jumped_on() {
        let g = game(&["#.P.......E..#", "##############"]);
        let mut r = Run::new(&g, 0, 0, 3);
        r.safe = 100_000;
        let mut seen = (99.0f32, 0.0f32);
        for _ in 0..3000 {
            r.step(&Held::default());
            for f in &r.foes { seen = (seen.0.min(f.x), seen.1.max(f.x)); }
        }
        assert!(seen.0 >= 0.9 && seen.0 < 2.0 && seen.1 > 11.0 && seen.1 <= 12.1, "{:?}", seen);
        let mut r = Run::new(&g, 0, 0, 3);
        r.x = r.foes[0].x + 0.1;
        r.y = 6.0;
        for _ in 0..90 { r.step(&Held::default()); }
        assert!(r.foes.is_empty() && r.hearts == 3);
    }

    #[test]
    fn building_playing_and_undoing() {
        let _one = crate::natives::tests_home();
        let mut m = Maker::new(None);
        assert!(folder().join("Moon cave.kbgame").exists());
        let (w, h) = m.size();
        let r = Rect::new(0, 0, w, h);
        let f = Maker::field(r);
        let before = m.game.clone();
        m.mouse(Mouse::Down(1), f.x + 5 * T + 3, f.y + 3, r);
        m.mouse(Mouse::Move, f.x + 6 * T + 3, f.y + 3, r);
        m.mouse(Mouse::Up(1), f.x + 6 * T + 3, f.y + 3, r);
        assert_eq!(&m.game.rooms[0][5..7], b"##");
        assert_eq!(Game::read(&std::fs::read_to_string(folder().join("First steps.kbgame")).unwrap()), Some(m.game.clone()));
        m.key(&Key { sym: Sym::Char('z'), mods: CTRL, repeat: false });
        assert_eq!(m.game, before);
        // without a start nothing begins
        m.tile = 16;
        let i = m.game.rooms[0].iter().position(|b| *b == b'P').unwrap();
        m.mouse(Mouse::Down(1), f.x + (i % W) as i32 * T + 3, f.y + (i / W) as i32 * T + 3, r);
        m.mouse(Mouse::Up(1), 0, 0, r);
        m.key(&Key::plain(Sym::F(5)));
        assert!(m.tab == Tab::Build && !m.said.is_empty());
        m.back();
        m.key(&Key::plain(Sym::F(5)));
        assert!(m.lively());
        m.key(&Key::plain(Sym::Right));
        std::thread::sleep(Duration::from_millis(200));
        m.tick();
        let x = m.run.as_ref().unwrap().x;
        assert!(x > 2.3, "{}", x);
        m.released(Sym::Right);
        assert!(!m.held.right);
        for t in [Tab::Build, Tab::Hero, Tab::Play] {
            m.show(t);
            m.draw(&mut Canvas::new(w, h), r, &crate::look::LOOKS[0]);
        }
    }
}
