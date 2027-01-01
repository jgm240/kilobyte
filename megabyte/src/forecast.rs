//! The weather window: now, hour by hour and the days to come, in as many
//! places as somebody likes. py/weather.py asks Open-Meteo.
use crate::edit::Field;
use crate::gfx::{fit, mix, text_width, wrap, Canvas, Color, Rect};
use crate::keys::{Key, Sym};
use crate::look::{config, home, Look};
use crate::more::Sky;
use crate::natives::{button, Mouse, Native};
use crate::wire::{answer, ask, Job};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WHITE: Color = 0xffffff;

#[derive(Clone, Debug, PartialEq, Default)]
struct Place {
    name: String,
    region: String,
    lat: String,
    lon: String,
}
fn places(t: &str) -> Vec<Place> {
    t.lines()
        .filter_map(|l| {
            let v: Vec<&str> = l.split('\t').collect();
            let ok = |s: &str| s.parse::<f64>().is_ok();
            (v.len() == 4 && ok(v[2]) && ok(v[3])).then(|| Place { name: v[0].into(), region: v[1].into(), lat: v[2].into(), lon: v[3].into() })
        })
        .collect()
}
fn list() -> PathBuf {
    home().join(".local/share/megabyte/weather-places")
}

#[derive(Default, Debug, Clone)]
struct Now {
    /// The time there: 2026-12-25T19:30
    time: String,
    temp: f32,
    feels: f32,
    humidity: Option<f32>,
    wind: Option<f32>,
    from: Option<f32>,
    gusts: Option<f32>,
    pressure: Option<f32>,
    code: u32,
    day: bool,
    air: Option<f32>,
}
#[derive(Default, Debug, Clone)]
struct Hour {
    time: String,
    temp: f32,
    chance: f32,
    rain: f32,
    code: u32,
    day: bool,
}
#[derive(Default, Debug, Clone)]
struct Day {
    date: String,
    code: u32,
    max: f32,
    min: f32,
    up: String,
    down: String,
    rain: f32,
    chance: f32,
    uv: Option<f32>,
}
#[derive(Default, Debug, Clone)]
struct Report {
    now: Now,
    hours: Vec<Hour>,
    days: Vec<Day>,
    by: String,
    /// Minutes, if it could not be asked again.
    old: Option<i32>,
}

fn read(t: &str) -> Option<Report> {
    let mut r = Report::default();
    let mut some = false;
    for l in t.lines() {
        let v: Vec<&str> = l.split('\t').collect();
        let n = |i: usize| v.get(i).and_then(|s| s.parse::<f32>().ok());
        let z = |i: usize| n(i).unwrap_or(0.0);
        let s = |i: usize| v.get(i).unwrap_or(&"").to_string();
        match v[0] {
            "NOW" => {
                r.now = Now { time: s(1), temp: n(2)?, feels: n(3).or(n(2))?, humidity: n(4), wind: n(5), from: n(6), gusts: n(7), pressure: n(8), code: z(10) as u32, day: z(11) > 0.0, air: n(13) };
                some = true;
            }
            "HOUR" => r.hours.push(Hour { time: s(1), temp: n(2)?, chance: z(3), rain: z(4), code: z(5) as u32, day: z(7) > 0.0 }),
            "DAY" => r.days.push(Day { date: s(1), code: z(2) as u32, max: n(3)?, min: n(4)?, up: s(5), down: s(6), rain: z(7), chance: z(8), uv: n(10) }),
            "FROM" => r.by = s(1),
            "OLD" => r.old = n(1).map(|n| n as i32),
            _ => {}
        }
    }
    (some && !r.days.is_empty()).then_some(r)
}

/// A code of the World Meteorological Organization, in words.
fn words(code: u32, day: bool) -> &'static str {
    match code {
        0 => if day { "Sunny" } else { "Clear" },
        1 => if day { "Mostly sunny" } else { "Mostly clear" },
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 => "Light snow",
        73 | 77 => "Snow",
        75 => "Heavy snow",
        80 => "Light showers",
        81 => "Showers",
        82 => "Heavy showers",
        85 | 86 => "Snow showers",
        95 => "Thunderstorm",
        96..=99 => "Thunderstorm, hail",
        _ => "Cloudy",
    }
}
fn sky(code: u32) -> Sky {
    match code {
        0 | 1 => Sky::Sun,
        2 => Sky::Some,
        45 | 48 => Sky::Fog,
        51..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85 | 86 => Sky::Snow,
        95..=99 => Sky::Storm,
        _ => Sky::Cloud,
    }
}
fn wet(h: &Hour) -> bool {
    (h.chance >= 50.0 || h.rain >= 0.2) && matches!(sky(h.code), Sky::Rain | Sky::Snow | Sky::Storm)
}
/// What to know before going out: when it begins or ends to rain.
fn hint(v: &[Hour]) -> String {
    let Some(first) = v.first() else { return String::new() };
    let what = |h: &Hour| match sky(h.code) { Sky::Snow => "Snow", Sky::Storm => "Thunderstorms", _ => "Rain" };
    if wet(first) {
        return match v.iter().take(18).find(|h| !wet(h)) {
            Some(h) => format!("{} until about {}", what(first), clock(&h.time)),
            None => format!("{} for the rest of the day", what(first)),
        };
    }
    match v.iter().take(18).find(|h| wet(h)) {
        Some(h) => format!("{} from about {}{}", what(h), clock(&h.time), if what(h) == "Snow" { "" } else { ": take an umbrella" }),
        None => "It stays dry for now".into(),
    }
}
/// "2026-12-25T19:30" as the clock says it.
fn clock(t: &str) -> String {
    let hm = t.get(11..16).unwrap_or("");
    let (Some(h), Some(m)) = (hm.get(..2).and_then(|h| h.parse::<i32>().ok()), hm.get(3..)) else { return hm.into() };
    if crate::look::twelve() {
        let p = if h < 12 { "am" } else { "pm" };
        if m == "00" { format!("{} {}", (h + 11) % 12 + 1, p) } else { format!("{}:{} {}", (h + 11) % 12 + 1, m, p) }
    } else {
        hm.into()
    }
}
fn weekday(date: &str) -> &'static str {
    let mut v = date.split('-').filter_map(|n| n.parse::<i32>().ok());
    let (Some(y), Some(m), Some(d)) = (v.next(), v.next(), v.next()) else { return "" };
    // (after Sakamoto)
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][(y + y / 4 - y / 100 + y / 400 + t[(m.clamp(1, 12) - 1) as usize] + d).rem_euclid(7) as usize]
}
fn compass(d: f32) -> &'static str {
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][((d / 45.0).round() as i32).rem_euclid(8) as usize]
}

/// A little moving picture of it, 22 x 22 squares of `n` pixels.
pub fn picture(c: &mut Canvas, x: i32, y: i32, n: i32, s: Sky, night: bool, t: f32) {
    let sun = |c: &mut Canvas, cx: i32, cy: i32, r: i32| {
        if night {
            // the moon, and a few stars that twinkle
            c.round(Rect::new(cx - r, cy - r, 2 * r, 2 * r), r, 0xf4eecb);
            for (a, b, w) in [(-2, -2, 2), (1, 2, 2), (2, -3, 1)] {
                c.fill(Rect::new(cx + a * n, cy + b * n, w * n, w * n), 0xd8cfa0);
            }
            for (i, (a, b)) in [(-9, -5), (9, -6), (-8, 6), (8, 5)].iter().enumerate() {
                if (t * 0.7 + i as f32 * 1.3).sin() > -0.6 {
                    c.fill(Rect::new(cx + a * n, cy + b * n, n, n), WHITE);
                }
            }
            return;
        }
        for i in 0..8 {
            let a = i as f32 * 0.785 + t * 0.25;
            for d in [r + 3 * n, r + 4 * n + (((t * 2.0).sin() + 1.0) * n as f32) as i32] {
                c.fill(Rect::new(cx + (a.cos() * d as f32) as i32 - n / 2, cy + (a.sin() * d as f32) as i32 - n / 2, n, n), 0xffc845);
            }
        }
        c.round(Rect::new(cx - r, cy - r, 2 * r, 2 * r), r, 0xffd35c);
    };
    let cloud = |c: &mut Canvas, x: i32, y: i32, tint: Color| {
        for (a, b, r) in [(5, 8, 4), (10, 5, 5), (16, 8, 4)] {
            c.round(Rect::new(x + (a - r) * n, y + (b - r) * n, 2 * r * n, 2 * r * n), r * n, tint);
        }
        c.round(Rect::new(x + n, y + 7 * n, 19 * n, 5 * n), 2 * n, tint);
    };
    let drift = ((t * 0.5).sin() * 1.5 * n as f32) as i32;
    match s {
        Sky::Sun => sun(c, x + 11 * n, y + 9 * n, 6 * n),
        Sky::Some => {
            sun(c, x + 15 * n, y + 6 * n, 5 * n);
            cloud(c, x + drift, y + 6 * n, 0xf4f4ff);
        }
        Sky::Fog => {
            for i in 0..5 {
                let d = ((t * 0.6 + i as f32).sin() * 2.0 * n as f32) as i32;
                c.round(Rect::new(x + n * (2 - i % 2) + d, y + n * (2 + i * 4), n * 18, n * 2), n, mix(0xd8d8e6, 0x8f95b8, i as u32 * 40));
            }
        }
        _ => {
            let dark = if s == Sky::Storm { 0x7a7f9a } else if s == Sky::Cloud { 0xe4e6f0 } else { 0xb4bace };
            if s == Sky::Cloud {
                cloud(c, x + 4 * n - drift, y - n, 0xb4bace);
            }
            cloud(c, x + drift, y + n, dark);
            for i in 0..if s == Sky::Cloud { 0 } else { 9 } {
                let speed = if s == Sky::Snow { 5.0 } else { 17.0 };
                let f = (t * speed + i as f32 * 3.7).rem_euclid(9.0);
                let px = x + n * (2 + i * 2) + if s == Sky::Snow { ((t * 2.0 + i as f32).sin() * n as f32) as i32 } else { -(f * n as f32 * 0.25) as i32 };
                let q = Rect::new(px, y + 13 * n + (f * n as f32) as i32, n, if s == Sky::Snow { n } else { 2 * n });
                c.fill(q, if s == Sky::Snow { 0xffffff } else { 0x5aa8f0 });
            }
            if s == Sky::Storm && t.rem_euclid(3.0) < 0.35 {
                for (i, (a, b)) in [(11, 12), (10, 14), (9, 16), (11, 16), (10, 18), (9, 20)].iter().enumerate() {
                    c.fill(Rect::new(x + a * n, y + b * n, n * if i == 3 { 1 } else { 2 }, 2 * n), 0xffe27a);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Place(usize),
    Add,
    Remove,
    Unit,
    Again,
    Day(usize),
    Found(usize),
    Never,
}
/// Looking for a place by its name.
struct Adding {
    field: Field,
    job: Option<Job>,
    found: Vec<Place>,
    sel: usize,
    message: String,
}

pub struct Forecast {
    places: Vec<Place>,
    at: usize,
    report: Option<Report>,
    here: Option<Job>,
    job: Option<Job>,
    asked: Instant,
    began: Instant,
    error: String,
    day: usize,
    f: bool,
    adding: Option<Adding>,
    hits: Vec<(Rect, Act)>,
}

fn unit_file() -> PathBuf {
    config().join("kilobyte/tiles-fahrenheit")
}

impl Forecast {
    pub fn new() -> Forecast {
        let now = Instant::now();
        let mut w = Forecast {
            places: places(&std::fs::read_to_string(list()).unwrap_or_default()),
            at: 0, report: None, here: None, job: None, asked: now, began: now, error: String::new(), day: 0, f: unit_file().exists(), adding: None, hits: vec![],
        };
        if !cfg!(test) {
            w.get();
        }
        w
    }
    fn get(&mut self) {
        self.asked = Instant::now();
        self.error.clear();
        match self.places.get(self.at) {
            Some(p) => self.job = Some(ask("weather.py", &["at", &p.lat, &p.lon])),
            None => self.here = Some(ask("weather.py", &["here"])),
        }
    }
    fn go(&mut self, i: usize) {
        (self.at, self.day, self.report) = (i, 0, None);
        self.get();
    }
    fn save(&self) {
        let t: String = self.places.iter().map(|p| format!("{}\t{}\t{}\t{}\n", p.name, p.region, p.lat, p.lon)).collect();
        if let Some(d) = list().parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(list(), t);
    }
    fn add(&mut self, p: Place) {
        self.adding = None;
        let i = match self.places.iter().position(|q| q.lat == p.lat && q.lon == p.lon) {
            Some(i) => i,
            None => {
                self.places.push(p);
                self.save();
                self.places.len() - 1
            }
        };
        self.go(i);
    }
    fn deg(&self, c: f32) -> String {
        let v = if self.f { c * 1.8 + 32.0 } else { c }.round();
        format!("{}°", if v == 0.0 { 0.0 } else { v })
    }
    fn speed(&self, k: f32) -> String {
        if self.f { format!("{:.0} mph", k / 1.609) } else { format!("{:.0} km/h", k) }
    }
    fn amount(&self, mm: f32) -> String {
        if self.f { format!("{:.2} in", mm / 25.4) } else if mm < 10.0 { format!("{:.1} mm", mm) } else { format!("{:.0} mm", mm) }
    }
    /// The hours the picture shows: from now on, or that whole day.
    fn hours(&self) -> &[Hour] {
        let Some(r) = &self.report else { return &[] };
        let v = &r.hours;
        let from = if self.day == 0 {
            // (the hour it is now belongs to it)
            let hour = r.now.time.get(..13).unwrap_or("");
            v.iter().position(|h| h.time.get(..13).unwrap_or("") >= hour).unwrap_or(0)
        } else {
            r.days.get(self.day).and_then(|d| v.iter().position(|h| h.time.starts_with(&d.date))).unwrap_or(v.len())
        };
        let step = v.get(1).zip(v.first()).map_or(1, |(b, a)| (b.time.get(11..13).unwrap_or("1").parse::<usize>().unwrap_or(1)).saturating_sub(a.time.get(11..13).unwrap_or("0").parse().unwrap_or(0))).max(1);
        &v[from..v.len().min(from + 24 / step + 1)]
    }
    fn facts(&self) -> Vec<(String, String)> {
        let Some(r) = &self.report else { return vec![] };
        let d = &r.days[self.day.min(r.days.len() - 1)];
        let mut v = vec![];
        if self.day == 0 {
            let n = &r.now;
            v.extend(n.humidity.map(|h| ("Humidity", format!("{:.0} %", h))));
            v.extend(n.wind.map(|w| ("Wind", format!("{} {}", self.speed(w), n.from.map_or("", compass)))));
            v.extend(n.gusts.filter(|g| *g > 30.0).map(|g| ("Gusts", self.speed(g))));
        }
        v.push(("Rain", if d.rain > 0.0 { self.amount(d.rain) } else { "none".into() }));
        v.extend(d.uv.map(|u| ("Sun strength", format!("{:.0}, {}", u, match u as i32 { 0..=2 => "low", 3..=5 => "medium", 6..=7 => "high", _ => "very high" }))));
        if self.day == 0 {
            v.extend(r.now.air.map(|a| ("Air", match a as i32 { 0..=19 => "very good", 20..=39 => "good", 40..=59 => "medium", 60..=79 => "poor", _ => "very poor" }.to_string())));
            v.extend(r.now.pressure.map(|p| ("Pressure", format!("{:.0} hPa", p))));
        }
        if !d.up.is_empty() {
            v.push(("Sunrise", clock(&d.up)));
            v.push(("Sunset", clock(&d.down)));
        }
        v.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    }
    fn act(&mut self, a: Act) {
        match a {
            Act::Place(i) => self.go(i),
            Act::Add => self.adding = Some(Adding { field: Field::default(), job: None, found: vec![], sel: 0, message: "Type the name of a town and press Enter.".into() }),
            Act::Remove => {
                if self.at < self.places.len() {
                    self.places.remove(self.at);
                    self.save();
                    self.go(0);
                }
            }
            Act::Unit => {
                self.f = !self.f;
                let _ = std::fs::create_dir_all(config().join("kilobyte"));
                let _ = if self.f { std::fs::write(unit_file(), "") } else { std::fs::remove_file(unit_file()) };
            }
            Act::Again => self.get(),
            Act::Day(i) => self.day = i,
            Act::Found(i) => {
                if let Some(p) = self.adding.as_ref().and_then(|a| a.found.get(i).cloned()) {
                    self.add(p);
                }
            }
            Act::Never => self.adding = None,
        }
    }
    /// The next hours as a line, with the rain below it.
    fn graph(&self, c: &mut Canvas, q: Rect, t: f32) {
        c.shade(q, 0x0a1020, 80);
        let v = self.hours();
        if v.len() < 2 {
            return;
        }
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(h.temp), b.max(h.temp)));
        let span = (hi - lo).max(4.0);
        let (x0, w) = (q.x + 26, q.w - 52);
        let x = |i: usize| x0 + w * i as i32 / (v.len() - 1) as i32;
        let (top, high) = (q.y + 50, (q.h - 50 - 34).max(12));
        let y = |t: f32| top + ((hi - t) / span * high as f32) as i32;
        // rain: how likely, as a bar; a full one is certain
        let step = (w / (v.len() as i32 - 1)).max(4);
        for (i, h) in v.iter().enumerate().filter(|(_, h)| h.chance >= 10.0) {
            let n = ((q.h - 40) as f32 * h.chance / 100.0) as i32;
            let b = Rect::new(x(i) - step / 2, q.bottom() - 20 - n, step - 2, n).and(q.inset(2));
            c.shade(b, if sky(h.code) == Sky::Snow { 0xe8f0ff } else { 0x4aa0f8 }, if wet(h) { 130 } else { 64 });
        }
        for i in 1..v.len() {
            for d in 0..3 {
                c.line(x(i - 1), y(v[i - 1].temp) + d, x(i), y(v[i].temp) + d, 0xffd35c);
            }
        }
        let every = (v.len() * 62).div_ceil(w.max(1) as usize).max(1);
        for (i, h) in v.iter().enumerate().step_by(every).filter(|(i, _)| x(*i) < q.right() - 20) {
            picture(c, x(i) - 11, q.y + 8, 1, sky(h.code), !h.day, t + i as f32);
            c.fill(Rect::new(x(i) - 2, y(h.temp) - 1, 5, 5), WHITE);
            let s = self.deg(h.temp);
            c.text(x(i) - text_width(&s) / 2, y(h.temp) - 19, &s, WHITE);
            let s = if self.day == 0 && i == 0 { "Now".into() } else { clock(&h.time) };
            c.text(x(i) - text_width(&s) / 2, q.bottom() - 18, &s, 0xd8deea);
        }
    }
    fn draw_adding(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let Some(a) = &mut self.adding else { return };
        c.shade(r, 0x0a1020, 150);
        let q = Rect::new(r.x + (r.w - 420.min(r.w - 24)) / 2, r.y + 30, 420.min(r.w - 24), (r.h - 60).min(400));
        c.chip(q, l.line);
        c.chip_in(q, 2, l.panel);
        c.text(q.x + 18, q.y + 14, "Which place?", l.text);
        a.field.draw(c, Rect::new(q.x + 16, q.y + 38, q.w - 32, 30), l, true);
        self.hits = vec![(Rect::new(q.right() - 90, q.y + 8, 76, 24).shift(-r.x, -r.y), Act::Never)];
        button(c, Rect::new(q.right() - 90, q.y + 8, 76, 24), "Cancel", l, false);
        let rows = ((q.h - 90) / 30).max(1) as usize;
        for (i, p) in a.found.iter().take(rows).enumerate() {
            let b = Rect::new(q.x + 16, q.y + 78 + i as i32 * 30, q.w - 32, 28);
            let on = i == a.sel;
            c.chip(b, if on { l.accent } else { l.well });
            crate::words::raw(|| c.text_fit(b.x + 10, b.y + 6, b.w / 2, &p.name, if on { l.on_accent } else { l.text }));
            let x = b.x + 20 + text_width(&fit(&p.name, b.w / 2));
            c.text_fit(x, b.y + 6, b.right() - x - 8, &p.region, if on { l.on_accent } else { l.dim });
            self.hits.push((b.shift(-r.x, -r.y), Act::Found(i)));
        }
        if a.found.is_empty() {
            let t = if a.job.is_some() { "Looking…" } else { &a.message };
            for (i, s) in wrap(t, q.w - 36).iter().enumerate() {
                c.text(q.x + 18, q.y + 82 + i as i32 * 18, s, l.dim);
            }
        }
    }
}

impl Native for Forecast {
    fn title(&self) -> String {
        match (self.places.get(self.at), &self.report) {
            (Some(p), Some(r)) => format!("{} {}", p.name, self.deg(r.now.temp)),
            _ => "Weather".into(),
        }
    }
    fn size(&self) -> (i32, i32) {
        (720, 560)
    }
    fn draw(&mut self, c: &mut Canvas, r: Rect, l: &Look) {
        let t = self.began.elapsed().as_secs_f32();
        let old = c.push_clip(r);
        self.hits.clear();
        let day = self.report.as_ref().and_then(|w| w.days.get(self.day));
        let (code, light) = match (&self.report, day) {
            (Some(w), _) if self.day == 0 => (w.now.code, w.now.day),
            (_, Some(d)) => (d.code, true),
            _ => (2, true),
        };
        let kind = sky(code);
        let (top, low) = match kind {
            _ if !light => if matches!(kind, Sky::Sun | Sky::Some) { (0x141a3c, 0x3a4a7c) } else { (0x1a2034, 0x414b66) },
            Sky::Sun | Sky::Some => (0x3a78c8, 0x86b8e0),
            Sky::Storm => (0x23243c, 0x555a78),
            Sky::Snow => (0x5f7598, 0x9fb0c8),
            _ => (0x46566f, 0x7787a0),
        };
        for y in (0..r.h).step_by(4) {
            c.fill(Rect::new(r.x, r.y + y, r.w, 4), mix(top, low, (y * 256 / r.h.max(1)) as u32));
        }
        // the places
        let mut hits = vec![];
        let mut x = 12;
        for (i, p) in self.places.iter().enumerate() {
            let s = fit(&p.name, 150);
            let q = Rect::new(x, 10, text_width(&s) + 22, 26);
            if q.right() > r.w - 120 {
                break;
            }
            button(c, q.shift(r.x, r.y), &s, l, i == self.at);
            hits.push((q, Act::Place(i)));
            x = q.right() + 6;
        }
        let q = Rect::new(x, 10, 104, 26);
        button(c, q.shift(r.x, r.y), "+ Add a place", l, false);
        hits.push((q, Act::Add));

        let bottom = r.h - 40;
        if let Some(w) = &self.report {
            let p = self.places.get(self.at).cloned().unwrap_or_default();
            let d = &w.days[self.day.min(w.days.len() - 1)];
            let sub = mix(WHITE, top, 40);
            let where_ = if p.region.is_empty() { p.name.clone() } else { format!("{}, {}", p.name, p.region) };
            c.text_fit(r.x + 24, r.y + 48, r.w - 220, &if self.day == 0 { format!("{}   {}", where_, clock(&w.now.time)) } else { format!("{}   {}", where_, weekday(&d.date)) }, sub);
            let big = self.deg(if self.day == 0 { w.now.temp } else { d.max });
            c.text_big(r.x + 24, r.y + 68, &big, WHITE, 4);
            let x = r.x + 40 + text_width(&big) * 4;
            let room = r.right() - 170 - x;
            c.text_big(x, r.y + 72, &fit(words(code, light), room / 2), WHITE, 2);
            let more = if self.day == 0 {
                format!("Feels like {}.  Today {} to {}", self.deg(w.now.feels), self.deg(d.min), self.deg(d.max))
            } else {
                format!("{} at night", self.deg(d.min))
            };
            c.text_fit(x, r.y + 108, room, &more, sub);
            let line = if self.day == 0 { hint(self.hours()) } else if d.chance >= 30.0 { format!("{} % chance of {}", d.chance, if sky(d.code) == Sky::Snow { "snow" } else { "rain" }) } else { "Probably dry".into() };
            c.text_fit(r.x + 24, r.y + 140, r.w - 200, &line, WHITE);
            picture(c, r.right() - 154, r.y + 44, 5, kind, !light, t);

            // the days at the bottom, what is left in the middle
            let tile = 104;
            let y = bottom - tile;
            let n = w.days.len().min(((r.w - 24) / 78).max(1) as usize) as i32;
            let step = (r.w - 24 + 6) / n;
            for (i, d) in w.days.iter().take(n as usize).enumerate() {
                let q = Rect::new(12 + i as i32 * step, y, step - 6, tile - 8);
                let a = q.shift(r.x, r.y);
                c.shade(a, if i == self.day { WHITE } else { 0x0a1020 }, if i == self.day { 60 } else { 80 });
                if i == self.day {
                    c.frame(a, 2, WHITE);
                }
                c.text_center(Rect::new(a.x, a.y + 5, a.w, 16), if i == 0 { "Today" } else { &weekday(&d.date)[..3] }, WHITE);
                picture(c, a.x + a.w / 2 - 22, a.y + 24, 2, sky(d.code), false, t + i as f32 * 1.7);
                let (hi, lo) = (self.deg(d.max), self.deg(d.min));
                let x = a.x + (a.w - text_width(&hi) - text_width(&lo) - 8) / 2;
                c.text(x, a.bottom() - 20, &hi, WHITE);
                c.text(x + text_width(&hi) + 8, a.bottom() - 20, &lo, sub);
                hits.push((q, Act::Day(i)));
            }
            let facts = self.facts();
            let cols = ((r.w - 24) / 112).clamp(1, facts.len().max(1) as i32);
            let rows = if y - 172 > 190 { (facts.len() as i32 + cols - 1) / cols } else { 0 };
            let fw = (r.w - 24) / cols;
            for (i, (k, v)) in facts.iter().enumerate().filter(|(i, _)| (*i as i32) < rows * cols) {
                let (a, b) = (r.x + 24 + (i as i32 % cols) * fw, r.y + 168 + (i as i32 / cols) * 40);
                c.text_fit(a, b, fw - 12, k, sub);
                c.text_fit(a, b + 16, fw - 12, v, WHITE);
            }
            let from = 168 + rows * 40 + if rows > 0 { 6 } else { 0 };
            if y - 8 - from > 80 {
                self.graph(c, Rect::new(r.x + 12, r.y + from, r.w - 24, y - 8 - from), t);
            }
        } else {
            picture(c, r.x + r.w / 2 - 80, r.y + 70, 7, Sky::Some, false, t);
            let s = if self.error.is_empty() { "Looking out of the window…" } else { &self.error };
            for (i, s) in wrap(s, r.w - 80).iter().enumerate() {
                c.text_center(Rect::new(r.x, r.y + 246 + i as i32 * 18, r.w, 18), s, WHITE);
            }
        }
        let mut x = 12;
        for (t, a) in [("Again", Act::Again), (if self.f { "Show °C" } else { "Show °F" }, Act::Unit), ("Remove this place", Act::Remove)] {
            if a == Act::Remove && self.places.len() < 2 {
                continue;
            }
            let q = Rect::new(x, r.h - 36, text_width(t) + 22, 26);
            button(c, q.shift(r.x, r.y), t, l, false);
            hits.push((q, a));
            x = q.right() + 6;
        }
        if let Some(w) = &self.report {
            let s = match w.old { Some(m) if m >= 90 => format!("No connection: from {} hours ago", (m + 30) / 60), Some(m) => format!("No connection: from {} minutes ago", m), None => format!("Weather data by {}", w.by) };
            c.text(r.right() - text_width(&s) - 16, r.bottom() - 31, &s, WHITE);
        }
        self.hits = hits;
        self.draw_adding(c, r, l);
        c.set_clip(old);
    }
    fn key(&mut self, k: &Key) -> bool {
        if let Some(a) = &mut self.adding {
            match k.sym {
                Sym::Esc => self.adding = None,
                Sym::Enter if !a.found.is_empty() => {
                    let p = a.found[a.sel].clone();
                    self.add(p);
                }
                Sym::Enter => {
                    let t = a.field.get();
                    if t.trim().chars().count() > 1 {
                        a.job = Some(ask("weather.py", &["find", t.trim()]));
                    }
                }
                Sym::Up => a.sel = a.sel.saturating_sub(1),
                Sym::Down => a.sel = (a.sel + 1).min(a.found.len().saturating_sub(1)),
                _ => {
                    let had = a.field.get();
                    let took = a.field.key(k);
                    if a.field.get() != had {
                        a.found.clear();
                    }
                    return took;
                }
            }
            return true;
        }
        let days = self.report.as_ref().map_or(1, |r| r.days.len());
        match k.sym {
            Sym::Left => self.day = self.day.saturating_sub(1),
            Sym::Right => self.day = (self.day + 1).min(days - 1),
            Sym::Up if self.at > 0 => self.go(self.at - 1),
            Sym::Down if self.at + 1 < self.places.len() => self.go(self.at + 1),
            Sym::Char('+' | 'a') => self.act(Act::Add),
            Sym::F(5) => self.get(),
            _ => return false,
        }
        true
    }
    fn mouse(&mut self, m: Mouse, x: i32, y: i32, _: Rect) -> bool {
        if !matches!(m, Mouse::Down(1) | Mouse::Double) {
            return false;
        }
        // (a double click is a second click here)
        match self.hits.iter().rev().find(|(q, _)| q.contains(x, y)).map(|h| h.1) {
            Some(a) => self.act(a),
            None => return false,
        }
        true
    }
    fn paste(&mut self, t: &str) -> bool {
        self.adding.as_mut().map(|a| a.field.insert(t)).is_some()
    }
    fn tick(&mut self) -> bool {
        if let Some(a) = answer(&mut self.here) {
            match a.map(|t| places(&t)) {
                Ok(v) if !v.is_empty() => {
                    self.places = v;
                    self.save();
                    self.go(0);
                }
                Ok(_) => self.error = "Where you are cannot be guessed. Add your place.".into(),
                Err(e) => self.error = e,
            }
        }
        if let Some(a) = answer(&mut self.job) {
            match a.map(|t| read(&t)) {
                Ok(Some(r)) => self.report = Some(r),
                Ok(None) => self.error = "The weather service said something that makes no sense.".into(),
                Err(e) => self.error = e,
            }
        }
        if let Some(a) = &mut self.adding {
            match answer(&mut a.job) {
                Some(Ok(t)) => {
                    (a.found, a.sel) = (places(&t), 0);
                    if a.found.is_empty() {
                        a.message = "There is no place of that name. Try its English name, or a larger town nearby.".into();
                    }
                }
                Some(Err(e)) => a.message = e,
                None => {}
            }
        }
        if self.job.is_none() && self.here.is_none() && !cfg!(test) && self.asked.elapsed() > Duration::from_secs(if self.report.as_ref().is_some_and(|r| r.old.is_none()) { 960 } else { 60 }) {
            self.get();
        }
        true
    }
    fn lively(&self) -> bool {
        true
    }
    fn dump(&self) -> String {
        let mut t = format!("{}\n{}\n", self.title(), self.error);
        if let Some(r) = &self.report {
            t += &format!("{}\n{}\nfrom {}\n", words(r.now.code, r.now.day), hint(self.hours()), r.by);
            t += &self.facts().iter().map(|(k, v)| format!("{}: {}\n", k, v)).collect::<String>();
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> String {
        let mut t = String::from("NOW\t2026-12-25T19:30\t5.6\t3.5\t82\t3.3\t6\t7.9\t1027.1\t64\t2\t0\t0.0\t45\n");
        for d in 25..=27 {
            for h in 0..24 {
                let rain = d == 25 && h >= 22;
                t += &format!("HOUR\t2026-12-{}T{:02}:00\t{}\t{}\t{}\t{}\t5\t{}\t0\n", d, h, h as f32 / 4.0, if rain { 80 } else { 0 }, if rain { 1.5 } else { 0.0 }, if rain { 61 } else { 3 }, (8..16).contains(&h) as u8);
            }
        }
        for d in 25..=27 {
            t += &format!("DAY\t2026-12-{d}\t61\t8.7\t-0.4\t2026-12-{d}T07:43\t2026-12-{d}T16:13\t2.6\t80\t8.5\t1.45\n");
        }
        t + "FROM\tOpen-Meteo.com\n"
    }
    fn window() -> Forecast {
        let mut w = Forecast::new();
        w.places = places("Graz\tStyria, Austria\t47.067\t15.442\nOslo\tNorway\t59.9\t10.75\nnonsense\n");
        w.f = false;
        w.job = Some(Job::ready(&some()));
        w.tick();
        w
    }

    #[test]
    fn now_and_later() {
        let mut w = window();
        assert_eq!(w.places.len(), 2);
        assert_eq!(w.title(), "Graz 6°");
        let v = w.hours();
        assert_eq!((v[0].time.as_str(), v.len()), ("2026-12-25T19:00", 25));
        assert_eq!(hint(v), "Rain from about 22:00: take an umbrella");
        assert_eq!(hint(&v[3..]), "Rain until about 00:00");
        assert_eq!(hint(&v[6..]), "It stays dry for now");
        w.key(&Key::parse("right").unwrap());
        assert_eq!(w.hours()[0].time, "2026-12-26T00:00");
        w.f = true;
        assert_eq!((w.deg(0.0), w.deg(-0.4), w.speed(16.09)), ("32°".into(), "31°".into(), "10 mph".into()));
        w.f = false;
        assert_eq!(w.deg(-0.4), "0°");
        assert!(read("nothing\n").is_none());
    }

    #[test]
    fn it_draws_at_every_size_and_days_can_be_clicked() {
        let mut w = window();
        let l = &crate::look::LOOKS[0];
        for (a, b) in [(720, 560), (300, 240), (1600, 1000), (420, 700), (120, 60)] {
            let mut c = Canvas::new(a, b);
            let r = Rect::new(0, 0, a, b);
            w.draw(&mut c, r, l);
            w.adding = Some(Adding { field: Field::new("Gra"), job: None, found: places(&"Graz\tStyria\t47\t15\n".repeat(9)), sel: 1, message: String::new() });
            w.draw(&mut c, r, l);
            w.adding = None;
        }
        let r = Rect::new(0, 0, 720, 560);
        w.draw(&mut Canvas::new(720, 560), r, l);
        let q = w.hits.iter().find(|h| h.1 == Act::Day(2)).unwrap().0;
        assert!(w.mouse(Mouse::Down(1), q.x + 4, q.y + 4, r));
        assert_eq!(w.day, 2);
        assert_eq!(weekday("2026-12-25"), "Friday");
        assert_eq!(weekday("2028-02-29"), "Tuesday");
        assert_eq!((compass(350.0), compass(90.0)), ("N", "E"));
    }
}
