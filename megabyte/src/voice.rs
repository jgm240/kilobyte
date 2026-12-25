//! The voices of the pets, made from nothing: folds that vibrate, breath, and a
//! throat and mouth that change their shape while it sounds; and the small
//! noises of eating, climbing and landing. No recordings. Every time a little
//! different, as with real animals.
use crate::games::Dice;

pub const RATE: usize = 22050;
pub const DT: f32 = 1.0 / RATE as f32;
const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    /// It says something.
    Call,
    /// It is stroked.
    Happy,
    /// Four bites, one after the other.
    Eat,
    /// It runs after a ball.
    Play,
}

/// A value over the course of a call: (0 to 1, value), smooth in between.
pub type Curve = &'static [(f32, f32)];
fn at(c: Curve, t: f32) -> f32 {
    let i = c.iter().position(|p| p.0 > t).unwrap_or(c.len());
    if i == 0 {
        return c[0].1;
    }
    if i == c.len() {
        return c[i - 1].1;
    }
    let (a, b) = (c[i - 1], c[i]);
    let f = (t - a.0) / (b.0 - a.0).max(1e-6);
    a.1 + (b.1 - a.1) * f * f * (3.0 - 2.0 * f)
}

/// One sound of a throat.
struct Call {
    seconds: f32,
    /// How fast the folds vibrate (Hz), and how loud that is.
    pitch: Curve,
    loud: Curve,
    /// Air that only rushes.
    breath: Curve,
    /// The resonances of throat and mouth: where (Hz), how wide, how strong.
    mouth: &'static [(Curve, f32, f32)],
    /// Above this (Hz) the folds have less and less to say.
    dark: f32,
    /// 0 a clear tone, 1 a hoarse one: every other swing is weaker, and none is
    /// quite as long as the last.
    rough: f32,
}

pub struct Rng(pub Dice);
impl Rng {
    /// -1 to 1
    pub fn next(&mut self) -> f32 {
        self.0.roll(1 << 16) as f32 / 32768.0 - 1.0
    }
    /// Around 1, by as much as `by`.
    fn near(&mut self, by: f32) -> f32 {
        1.0 + self.next() * by
    }
}

/// A resonance that may move while it sounds.
#[derive(Default, Clone, Copy)]
struct Band {
    a: f32,
    b: f32,
    high: f32,
}
impl Band {
    fn pass(&mut self, x: f32, hz: f32, wide: f32) -> f32 {
        let g = (std::f32::consts::PI * hz.clamp(30.0, 10000.0) * DT).tan();
        let k = (wide / hz.max(30.0)).clamp(0.02, 2.0);
        let v = (x - self.b - (g + k) * self.a) / (1.0 + g * (g + k));
        let y = self.a + g * v;
        self.a = y + g * v;
        let low = self.b + g * y;
        self.b = low + g * y;
        self.high = v;
        y * k
    }
    /// Only what is higher than that.
    fn above(&mut self, x: f32, hz: f32, wide: f32) -> f32 {
        self.pass(x, hz, wide);
        self.high
    }
}

/// A rougher throat, or a reed: every overtone of the folds is as strong as the
/// ground tone, grit tears them up, the resonances have steep sides, and below
/// `floor` there is nothing. (Without that a bark sounds like an owl.)
struct Rough {
    seconds: f32,
    pitch: Curve,
    loud: Curve,
    breath: Curve,
    /// 0 clear, 1 torn to pieces
    grit: Curve,
    mouth: &'static [(Curve, f32, f32)],
    dark: f32,
    floor: f32,
    /// How much the pitch wanders.
    wobble: f32,
}
fn shout(c: &Rough, r: &mut Rng) -> Vec<f32> {
    let (higher, n) = (r.near(0.03), (c.seconds * r.near(0.06) * RATE as f32) as usize);
    let mut bands = vec![[Band::default(); 2]; c.mouth.len()];
    let mut low = [Band::default(); 2];
    let (mut phase, mut swing, mut stretch, mut last) = (0.0f32, 1.0f32, 1.0f32, 0.0f32);
    let (mut dark, mut air, mut slow, mut wander) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        wander += (r.next() - wander) * 0.002;
        let grit = at(c.grit, t);
        let step = at(c.pitch, t) * higher * (1.0 + wander * c.wobble) * stretch * DT;
        phase += step;
        if phase >= 1.0 {
            phase -= 1.0;
            swing = 1.0 - grit * 0.65 * r.next().abs();
            stretch = r.near(0.003 + 0.13 * grit);
        }
        let edge = if phase < step { let q = phase / step; q + q - q * q - 1.0 } else if phase > 1.0 - step { let q = (phase - 1.0) / step; q * q + q + q + 1.0 } else { 0.0 };
        let saw = 2.0 * phase - 1.0 - edge;
        let puff = (last - saw) * swing * 0.9;
        last = saw;
        let white = r.next();
        slow += (white - slow) * 0.5;
        air += (white - air) * 0.7;
        dark += (puff - dark) * (1.0 - (-TAU * c.dark * DT).exp());
        let torn = grit * slow * 0.55 * (1.0 - 0.6 * phase);
        let x = (dark * 2.2 + torn) * at(c.loud, t) + air * at(c.breath, t);
        let mut y = 0.0;
        for (k, (b, (hz, wide, level))) in bands.iter_mut().zip(c.mouth).enumerate() {
            let h = at(hz, t);
            let once = b[0].pass(x, h, *wide);
            let v = b[1].pass(once, h, wide * 1.5) * level * 1.6;
            y += if k % 2 == 0 { v } else { -v };
        }
        for b in &mut low {
            y = b.above(y, c.floor, c.floor * 1.4);
        }
        out.push(y);
    }
    fade(&mut out, 0.002, 0.012);
    out
}

fn sing(c: &Call, r: &mut Rng) -> Vec<f32> {
    let (higher, longer) = (r.near(0.05), r.near(0.1));
    let n = (c.seconds * longer * RATE as f32) as usize;
    let mut bands = vec![Band::default(); c.mouth.len()];
    let (mut phase, mut swing, mut odd) = (0.0f32, 1.0f32, false);
    let (mut dark, mut drift, mut hiss) = (0.0f32, 0.0f32, 0.0f32);
    let mut stretch = 1.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        // the folds: a sawtooth, rounded where it falls so that nothing folds back
        drift += (r.next() * 0.02 - drift) * 0.004;
        let hz = at(c.pitch, t) * higher * (1.0 + drift * 6.0) * stretch;
        let step = hz * DT;
        phase += step;
        if phase >= 1.0 {
            phase -= 1.0;
            odd = !odd;
            swing = (1.0 - if odd { 0.55 * c.rough } else { 0.0 }) * r.near(0.05 + 0.35 * c.rough);
            stretch = r.near(0.004 + 0.05 * c.rough);
        }
        let edge = if phase < step { let q = phase / step; q + q - q * q - 1.0 } else if phase > 1.0 - step { let q = (phase - 1.0) / step; q * q + q + q + 1.0 } else { 0.0 };
        let folds = (2.0 * phase - 1.0 - edge) * swing;
        dark += (folds - dark) * (1.0 - (-TAU * c.dark * DT).exp());
        // breath comes in puffs while the folds are open
        let white = r.next();
        hiss += (white - hiss) * 0.75;
        let air = hiss * at(c.breath, t) * (0.6 + 0.4 * (1.0 - phase));
        let x = dark * at(c.loud, t) + air;
        let mut y = x * 0.04;
        for (k, (b, (hz, wide, level))) in bands.iter_mut().zip(c.mouth).enumerate() {
            let v = b.pass(x, at(hz, t), *wide) * level;
            y += if k % 2 == 0 { v } else { -v };
        }
        out.push(y);
    }
    fade(&mut out, 0.003, 0.012);
    out
}

/// No click at the beginning and the end.
pub fn fade(x: &mut [f32], a: f32, b: f32) {
    let n = x.len();
    let (a, b) = ((a * RATE as f32) as usize + 1, (b * RATE as f32) as usize + 1);
    for i in 0..n {
        x[i] *= (i as f32 / a as f32).min((n - i) as f32 / b as f32).min(1.0);
    }
}
/// Put a sound into another one, from a moment on.
pub fn put(out: &mut Vec<f32>, when: f32, x: &[f32], loud: f32) {
    let from = (when.max(0.0) * RATE as f32) as usize;
    if out.len() < from + x.len() {
        out.resize(from + x.len(), 0.0);
    }
    out[from..].iter_mut().zip(x).for_each(|(o, v)| *o += v * loud);
}
/// Something struck: tones that die away, each (Hz, seconds, strength), and falls
/// in pitch by `drop` at the very first.
pub fn struck(tones: &[(f32, f32, f32)], drop: f32, tick: f32, r: &mut Rng) -> Vec<f32> {
    let long = tones.iter().map(|t| t.1).fold(0.0, f32::max) * 5.0;
    let n = (long * RATE as f32) as usize;
    let mut phases = vec![0.0f32; tones.len()];
    let mut out: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 * DT;
            let mut y = r.next() * tick * (-t / 0.0025).exp();
            for (p, (hz, die, s)) in phases.iter_mut().zip(tones) {
                *p += TAU * hz * (1.0 + drop * (-t / 0.012).exp()) * DT;
                y += p.sin() * (-t / die).exp() * s;
            }
            y
        })
        .collect();
    fade(&mut out, 0.0008, 0.01);
    out
}
/// Rushing air or rustling: (0 to 1, strength), between two pitches.
pub fn rush(seconds: f32, loud: Curve, hz: Curve, wide: f32, r: &mut Rng) -> Vec<f32> {
    let n = (seconds * RATE as f32) as usize;
    let (mut b, mut b2) = (Band::default(), Band::default());
    let mut out: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let x = r.next() * at(loud, t);
            b.pass(x, at(hz, t), wide) + 0.5 * b2.pass(x, at(hz, t) * 2.3, wide * 1.6)
        })
        .collect();
    fade(&mut out, 0.004, 0.02);
    out
}
/// A bite into something crisp, slowly: krrrunch. Hundreds of cracks, a few large
/// and very many small ones, in heaps and without a pitch; and nothing low, or it
/// would be a knock on a table. `tone`: how bright (Hz).
fn crunch(tone: f32, r: &mut Rng) -> Vec<f32> {
    const CRACKS: Curve = &[(0.0, 500.0), (0.25, 1700.0), (0.5, 2400.0), (0.75, 1000.0), (1.0, 100.0)];
    const LOUD: Curve = &[(0.0, 0.5), (0.4, 1.0), (0.7, 0.6), (1.0, 0.05)];
    let n = (0.36 * r.near(0.08) * RATE as f32) as usize;
    let mut x = vec![0.0f32; n + 800];
    let burst = |x: &mut Vec<f32>, i: usize, a: f32, r: &mut Rng| {
        let die = 0.0014 * (0.5 + 0.9 * a.sqrt()) * RATE as f32;
        let (soft, mut v) = (0.65 + 0.3 * r.next(), 0.0);
        for k in 0..((die * 6.0) as usize).min(x.len() - i) {
            v += (r.next() - v) * soft;
            x[i + k] += v * a * (k as f32 / 3.0).min(1.0) * (-(k as f32) / die).exp();
        }
    };
    for (k, a) in [0.3, 0.15, 0.21, 0.1, 0.09].into_iter().enumerate() {
        let i = (0.002 + 0.0016 * (k * k) as f32 * r.near(0.4)) * RATE as f32;
        burst(&mut x, i as usize, a, r);
    }
    let mut heap = 1.0;
    let unit = |r: &mut Rng| (r.next() + 1.0) / 2.0;
    for i in 0..n {
        let t = i as f32 / n as f32;
        if unit(r) < 45.0 * DT {
            heap = 0.15 + 1.9 * unit(r) * unit(r);
        }
        if unit(r) < at(CRACKS, t) * heap * DT {
            let large = (0.05 * (unit(r) + 1e-6).powf(-1.0 / 1.35)).min(1.0);
            burst(&mut x, i, large * at(LOUD, t), r);
        }
    }
    // the large ones are held back, so that the small ones are heard
    let (mut m, mut top, mut low, mut dull) = (Band::default(), Band::default(), [Band::default(); 2], 0.0);
    let k = 1.0 - (-TAU * 9000.0 * DT).exp();
    for v in x.iter_mut() {
        let y = (*v * 3.0).tanh() / 3f32.tanh();
        let y = y + 0.8 * m.pass(y, tone, tone);
        let y = y + 0.7 * top.pass(y, tone * 2.4, tone * 2.0);
        dull += (y - dull) * k;
        *v = low.iter_mut().fold(dull, |y, b| b.above(y, 750.0, 1050.0));
    }
    fade(&mut x, 0.0005, 0.03);
    x
}
/// A mouth that opens and closes on something wet.
fn smack(r: &mut Rng) -> Vec<f32> {
    let mut out = rush(0.07, &[(0.0, 0.0), (0.15, 0.9), (0.4, 0.25), (1.0, 0.0)], &[(0.0, 700.0), (0.5, 1700.0), (1.0, 900.0)], 420.0, r);
    let tick = struck(&[(1500.0 * r.near(0.2), 0.004, 0.5), (620.0, 0.007, 0.4)], 0.3, 0.3, r);
    put(&mut out, 0.055, &tick, 0.8);
    out
}
fn gulp(r: &mut Rng) -> Vec<f32> {
    let n = (0.13 * RATE as f32) as usize;
    let mut p = 0.0f32;
    let k = r.near(0.1);
    let mut out: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            p += TAU * k * at(&[(0.0, 420.0), (0.35, 190.0), (0.6, 260.0), (1.0, 520.0)], t) * DT;
            p.sin() * at(&[(0.0, 0.0), (0.1, 0.8), (0.4, 0.35), (0.65, 0.9), (1.0, 0.0)], t)
        })
        .collect();
    fade(&mut out, 0.004, 0.01);
    out
}

// --- the calls ----------------------------------------------------------------------------------------
/// mi - a - ow: soft, the mouth nearly closed at both ends.
const MEOW: Rough = Rough {
    seconds: 0.55,
    pitch: &[(0.0, 400.0), (0.25, 500.0), (0.55, 480.0), (1.0, 340.0)],
    loud: &[(0.0, 0.0), (0.12, 0.3), (0.35, 1.0), (0.65, 0.6), (0.85, 0.22), (1.0, 0.0)],
    breath: &[(0.0, 0.02), (0.4, 0.05), (1.0, 0.02)],
    grit: &[(0.0, 0.06)],
    mouth: &[(&[(0.0, 450.0), (0.12, 600.0), (0.4, 1300.0), (0.7, 950.0), (1.0, 500.0)], 560.0, 0.8), (&[(0.0, 1700.0), (0.12, 3300.0), (0.4, 2700.0), (0.75, 1700.0), (1.0, 1100.0)], 660.0, 1.3), (&[(0.0, 4600.0)], 1000.0, 0.75)],
    dark: 2300.0,
    floor: 300.0,
    wobble: 0.2,
};
/// Short, with rolled lips: brrt?
const TRILL: Call = Call {
    seconds: 0.34,
    pitch: &[(0.0, 360.0), (0.5, 480.0), (1.0, 720.0)],
    loud: &[(0.0, 0.0), (0.08, 0.8), (0.16, 0.25), (0.25, 0.85), (0.33, 0.28), (0.42, 0.9), (0.5, 0.4), (0.62, 1.0), (0.85, 0.7), (1.0, 0.0)],
    breath: &[(0.0, 0.04), (1.0, 0.04)],
    mouth: &[(&[(0.0, 480.0), (0.6, 700.0), (1.0, 1050.0)], 200.0, 1.0), (&[(0.0, 1700.0), (1.0, 2500.0)], 340.0, 0.5), (&[(0.0, 4000.0)], 600.0, 0.2)],
    dark: 2000.0,
    rough: 0.1,
};
/// A bark is a blow: loudest at once, torn to pieces, and its pitch only falls.
const BARK: Rough = Rough {
    seconds: 0.15,
    pitch: &[(0.0, 330.0), (0.1, 300.0), (0.5, 210.0), (1.0, 130.0)],
    loud: &[(0.0, 0.0), (0.04, 1.0), (0.3, 0.8), (0.6, 0.32), (1.0, 0.0)],
    breath: &[(0.0, 0.5), (0.06, 0.55), (0.35, 0.2), (1.0, 0.03)],
    grit: &[(0.0, 1.0), (0.5, 0.8), (1.0, 0.5)],
    mouth: &[(&[(0.0, 560.0), (0.18, 980.0), (0.55, 760.0), (1.0, 430.0)], 330.0, 1.0), (&[(0.0, 1150.0), (0.2, 1650.0), (1.0, 1000.0)], 420.0, 0.75), (&[(0.0, 2700.0)], 700.0, 0.4), (&[(0.0, 3900.0)], 1000.0, 0.18)],
    dark: 1500.0,
    floor: 330.0,
    wobble: 0.0,
};
const WHINE: Call = Call {
    seconds: 0.5,
    pitch: &[(0.0, 620.0), (0.3, 980.0), (0.7, 1080.0), (1.0, 700.0)],
    loud: &[(0.0, 0.0), (0.2, 0.6), (0.6, 0.8), (1.0, 0.0)],
    breath: &[(0.0, 0.03)],
    mouth: &[(&[(0.0, 800.0), (0.5, 1100.0), (1.0, 800.0)], 260.0, 1.0), (&[(0.0, 2300.0)], 420.0, 0.35)],
    dark: 1500.0,
    rough: 0.03,
};
/// Of the penguins that bray like donkeys: air in with a hoot, out with a honk.
const PENGUIN_IN: Call = Call {
    seconds: 0.17,
    pitch: &[(0.0, 330.0), (0.5, 430.0), (1.0, 400.0)],
    loud: &[(0.0, 0.0), (0.3, 0.45), (0.8, 0.5), (1.0, 0.0)],
    breath: &[(0.0, 0.1), (0.5, 0.3), (1.0, 0.1)],
    mouth: &[(&[(0.0, 520.0)], 200.0, 1.0), (&[(0.0, 1300.0)], 320.0, 0.4), (&[(0.0, 2700.0)], 600.0, 0.15)],
    dark: 1500.0,
    rough: 0.25,
};
const PENGUIN_OUT: Call = Call {
    seconds: 0.72,
    pitch: &[(0.0, 210.0), (0.12, 285.0), (0.6, 270.0), (0.85, 235.0), (1.0, 170.0)],
    loud: &[(0.0, 0.0), (0.06, 0.9), (0.5, 1.0), (0.85, 0.7), (1.0, 0.0)],
    breath: &[(0.0, 0.1), (0.5, 0.14), (1.0, 0.1)],
    mouth: &[(&[(0.0, 480.0), (0.15, 760.0), (0.8, 700.0), (1.0, 480.0)], 170.0, 1.0), (&[(0.0, 1250.0), (0.2, 1550.0), (1.0, 1200.0)], 260.0, 0.85), (&[(0.0, 2600.0)], 420.0, 0.5), (&[(0.0, 3800.0)], 700.0, 0.22)],
    dark: 3000.0,
    rough: 0.45,
};
/// The small grunt of a rabbit that runs in circles around somebody's feet.
const RABBIT: Rough = Rough {
    seconds: 0.05,
    pitch: &[(0.0, 300.0), (0.4, 350.0), (1.0, 260.0)],
    loud: &[(0.0, 0.0), (0.2, 1.0), (0.6, 0.7), (1.0, 0.0)],
    breath: &[(0.0, 0.1), (0.4, 0.15), (1.0, 0.02)],
    grit: &[(0.0, 0.45)],
    mouth: &[(&[(0.0, 1150.0)], 330.0, 1.0), (&[(0.0, 2700.0)], 560.0, 0.6)],
    dark: 1500.0,
    floor: 700.0,
    wobble: 0.0,
};
/// wow - wow - wow, hoarse.
const FOX: Rough = Rough {
    seconds: 0.19,
    pitch: &[(0.0, 480.0), (0.25, 620.0), (0.6, 560.0), (1.0, 330.0)],
    loud: &[(0.0, 0.0), (0.15, 0.8), (0.45, 1.0), (0.8, 0.4), (1.0, 0.0)],
    breath: &[(0.0, 0.35), (0.3, 0.3), (1.0, 0.05)],
    grit: &[(0.0, 1.0)],
    mouth: &[(&[(0.0, 600.0), (0.4, 1350.0), (1.0, 600.0)], 380.0, 1.0), (&[(0.0, 1300.0), (0.4, 2300.0), (1.0, 1300.0)], 480.0, 0.8), (&[(0.0, 3900.0)], 1000.0, 0.4)],
    dark: 2600.0,
    floor: 600.0,
    wobble: 0.0,
};
const FOX_SQUEAL: Call = Call {
    seconds: 0.3,
    pitch: &[(0.0, 850.0), (0.25, 1350.0), (0.6, 1250.0), (1.0, 900.0)],
    loud: &[(0.0, 0.0), (0.15, 0.7), (0.6, 0.9), (1.0, 0.0)],
    breath: &[(0.0, 0.15), (1.0, 0.1)],
    mouth: &[(&[(0.0, 1200.0), (0.4, 1700.0), (1.0, 1200.0)], 380.0, 1.0), (&[(0.0, 3200.0)], 600.0, 0.5), (&[(0.0, 4900.0)], 900.0, 0.2)],
    dark: 2800.0,
    rough: 0.25,
};
/// A reed more than a throat: it buzzes, and talks through its nose.
const QUACK: Rough = Rough {
    seconds: 0.22,
    pitch: &[(0.0, 95.0), (0.15, 118.0), (0.6, 110.0), (1.0, 85.0)],
    loud: &[(0.0, 0.0), (0.05, 0.55), (0.16, 1.0), (0.65, 0.85), (0.88, 0.35), (1.0, 0.0)],
    breath: &[(0.0, 0.1), (0.15, 0.05), (1.0, 0.06)],
    grit: &[(0.0, 0.7), (0.3, 0.4), (1.0, 0.7)],
    mouth: &[(&[(0.0, 600.0), (0.2, 1100.0), (0.75, 1000.0), (1.0, 700.0)], 200.0, 1.0), (&[(0.0, 1500.0), (0.2, 2100.0), (1.0, 1700.0)], 300.0, 0.9), (&[(0.0, 3200.0)], 500.0, 0.5), (&[(0.0, 4700.0)], 900.0, 0.25)],
    dark: 5000.0,
    floor: 600.0,
    wobble: 0.0,
};
/// Ducks among themselves.
const CHATTER: Rough = Rough {
    seconds: 0.099,
    pitch: &[(0.0, 95.0), (0.15, 118.0), (0.6, 110.0), (1.0, 85.0)],
    loud: &[(0.0, 0.0), (0.05, 0.55), (0.16, 1.0), (0.65, 0.85), (0.88, 0.35), (1.0, 0.0)],
    breath: &[(0.0, 0.08)],
    grit: &[(0.0, 0.7), (0.3, 0.4), (1.0, 0.7)],
    mouth: &[(&[(0.0, 600.0), (0.2, 1100.0), (0.75, 1000.0), (1.0, 700.0)], 200.0, 1.0), (&[(0.0, 1500.0), (0.2, 2100.0), (1.0, 1700.0)], 300.0, 0.9), (&[(0.0, 3200.0)], 500.0, 0.5), (&[(0.0, 4700.0)], 900.0, 0.25)],
    dark: 2200.0,
    floor: 600.0,
    wobble: 0.0,
};
/// Very quiet: a tortoise that lets its breath go.
const TURTLE: Call = Call {
    seconds: 0.42,
    pitch: &[(0.0, 120.0), (0.3, 145.0), (1.0, 88.0)],
    loud: &[(0.0, 0.0), (0.2, 0.5), (0.6, 0.35), (1.0, 0.0)],
    breath: &[(0.0, 0.05), (0.4, 0.22), (1.0, 0.1)],
    mouth: &[(&[(0.0, 380.0), (0.4, 520.0), (1.0, 360.0)], 200.0, 1.0), (&[(0.0, 1150.0)], 360.0, 0.4), (&[(0.0, 2500.0)], 900.0, 0.2)],
    dark: 900.0,
    rough: 0.5,
};

/// About 26 beats a second, breathing in and out.
fn purr(seconds: f32, r: &mut Rng) -> Vec<f32> {
    let mut out = vec![0.0; (seconds * RATE as f32) as usize];
    let (mut t, k) = (0.02f32, r.near(0.06));
    while t < seconds - 0.08 {
        // out: longer and louder; in: a little faster and brighter
        let breath = (t / 1.25).fract();
        let (inward, part) = if breath < 0.56 { (false, breath / 0.56) } else { (true, (breath - 0.56) / 0.44) };
        let loud = (part * std::f32::consts::PI).sin().max(0.0).powf(0.45) * if inward { 0.62 } else { 1.0 };
        let up = if inward { 1.18 } else { 1.0 };
        let mut beat = struck(&[(78.0 * up, 0.011, 0.8), (165.0 * up, 0.009, 0.75), (330.0 * up * r.near(0.05), 0.006, 0.7), (640.0 * up * r.near(0.1), 0.0035, 0.5)], 0.15, 0.0, r);
        let air = rush(0.03, &[(0.0, 0.0), (0.2, 0.5), (1.0, 0.0)], &[(0.0, 900.0), (1.0, 520.0)], 700.0, r);
        put(&mut beat, 0.0, &air, if inward { 0.5 } else { 0.35 });
        put(&mut out, t, &beat, loud * r.near(0.12));
        t += k * r.near(0.035) / if inward { 27.5 } else { 25.0 };
    }
    out.truncate((seconds * RATE as f32) as usize);
    fade(&mut out, 0.15, 0.25);
    out
}
/// Take the hiss off: less and less above that pitch.
fn soften(x: &mut [f32], hz: f32) {
    let (k, mut a, mut b) = (1.0 - (-TAU * hz * DT).exp(), 0.0, 0.0);
    for v in x {
        a += (*v - a) * k;
        b += (a - b) * k;
        *v = b;
    }
}
fn sniffs(n: i32, each: f32, hz: f32, r: &mut Rng) -> Vec<f32> {
    let (mut out, mut t) = (vec![], 0.0);
    for i in 0..n {
        let inward = i % 2 == 0;
        let long = each * r.near(0.25) * if inward { 0.8 } else { 1.0 };
        let mut x = vec![];
        let up: Curve = if inward { &[(0.0, 0.8), (1.0, 1.3)] } else { &[(0.0, 1.1), (1.0, 0.7)] };
        let loud: Curve = if inward { &[(0.0, 0.0), (0.7, 1.0), (1.0, 0.0)] } else { &[(0.0, 0.0), (0.2, 1.0), (1.0, 0.0)] };
        let m = (long * RATE as f32) as usize;
        let mut b = [Band::default(); 3];
        for k in 0..m {
            let p = k as f32 / m as f32;
            // a wet little nose: the air flutters
            let flutter = 0.75 + 0.25 * (TAU * 63.0 * k as f32 * DT + r.next() * 0.5).sin();
            let v = r.next() * at(loud, p) * flutter;
            let f = hz * at(up, p);
            x.push(b[0].pass(v, f, f * 0.5) + 0.6 * b[1].pass(v, f * 2.1, f * 0.7) + 0.3 * b[2].pass(v, f * 0.35, f * 0.3));
        }
        fade(&mut x, 0.003, 0.01);
        put(&mut out, t, &x, if inward { 0.75 } else { 1.0 } * r.near(0.25));
        t += long + each * 0.22 * (1.0 + r.next());
    }
    soften(&mut out, hz * 2.2);
    out
}
/// A hind leg on the ground.
fn stamp(r: &mut Rng) -> Vec<f32> {
    let mut x = struck(&[(72.0, 0.045, 1.0), (140.0, 0.028, 0.7), (265.0, 0.013, 0.45), (610.0, 0.006, 0.2)], 0.6, 0.35, r);
    let dust = rush(0.06, &[(0.0, 0.5), (1.0, 0.0)], &[(0.0, 1500.0), (1.0, 700.0)], 900.0, r);
    put(&mut x, 0.002, &dust, 0.35);
    x
}

/// A call several times: how long after the one before, and how loud.
fn many(out: &mut Vec<f32>, c: &Call, v: &[(f32, f32)], r: &mut Rng) {
    let mut t = 0.0;
    for (wait, loud) in v {
        t += wait * r.near(0.1);
        let x = sing(c, r);
        put(out, t, &x, *loud);
    }
}

fn shouts(out: &mut Vec<f32>, c: &Rough, v: &[(f32, f32)], r: &mut Rng) {
    let mut t = 0.0;
    for (wait, loud) in v {
        t += wait * r.near(0.07);
        let x = shout(c, r);
        put(out, t, &x, *loud);
    }
}

/// What an animal is to be heard with: samples from -1 to 1.
fn heard(kind: &str, what: What, r: &mut Rng) -> Vec<f32> {
    let mut out = vec![];
    if what == What::Eat {
        for i in 0..4 {
            let when = 0.15 + 0.42 * i as f32;
            let (x, loud) = match kind {
                "dog" => (crunch(1350.0, r), 1.0),
                "rabbit" => (crunch(1600.0, r), 1.0),
                "hedgehog" => (crunch(1800.0, r), 0.9),
                "turtle" => (crunch(2300.0, r), 0.6),
                "penguin" if i == 3 => (gulp(r), 0.9),
                _ => (smack(r), 0.8),
            };
            put(&mut out, when * r.near(0.03), &x, loud * r.near(0.12));
        }
        return out;
    }
    match (kind, what) {
        ("cat", What::Happy) => out = purr(2.6, r),
        ("cat", What::Play) => many(&mut out, &TRILL, &[(0.0, 1.0)], r),
        ("cat", _) => shouts(&mut out, &MEOW, &[(0.0, 1.0)], r),
        ("dog", What::Happy) => {
            many(&mut out, &WHINE, &[(0.0, 0.5)], r);
            let x = sniffs(8, 0.13, 1250.0, r);
            put(&mut out, 0.55, &x, 0.8);
        }
        ("dog", What::Play) => shouts(&mut out, &BARK, &[(0.0, 1.0), (0.27, 0.9), (0.27, 1.0)], r),
        ("dog", _) => shouts(&mut out, &BARK, &[(0.0, 1.0), (0.34, 0.85)], r),
        ("penguin", What::Happy) => many(&mut out, &PENGUIN_IN, &[(0.0, 0.8), (0.24, 0.9)], r),
        ("penguin", _) => {
            many(&mut out, &PENGUIN_IN, &[(0.0, 0.6), (0.27, 0.75)], r);
            many(&mut out, &PENGUIN_OUT, &[(0.52, 1.0)], r);
        }
        ("rabbit", What::Happy) => {
            // teeth that rub on each other: a rabbit's purring
            let mut t = 0.0;
            for i in 0..16 {
                let x = struck(&[(2300.0 * r.near(0.15), 0.0022, 0.6), (1150.0, 0.003, 0.4)], 0.0, 0.5, r);
                put(&mut out, t, &x, (0.35 + 0.3 * (i as f32 / 5.0 * TAU).sin().abs()) * r.near(0.3));
                t += 0.085 * r.near(0.2);
            }
        }
        ("rabbit", What::Play) => shouts(&mut out, &RABBIT, &[(0.0, 0.9), (0.11, 1.0), (0.1, 0.8), (0.13, 0.9), (0.11, 0.6)], r),
        ("rabbit", _) => {
            for (t, loud) in [(0.0, 1.0), (0.31, 0.85)] {
                let x = stamp(r);
                put(&mut out, t, &x, loud);
            }
        }
        ("fox", What::Happy) => many(&mut out, &FOX_SQUEAL, &[(0.0, 0.9), (0.33, 0.7)], r),
        ("fox", _) => shouts(&mut out, &FOX, &[(0.0, 0.8), (0.26, 1.0), (0.26, 0.8)], r),
        ("duck", What::Happy) => shouts(&mut out, &CHATTER, &[(0.0, 0.6), (0.13, 0.5), (0.16, 0.65), (0.12, 0.45), (0.14, 0.4)], r),
        ("duck", _) => shouts(&mut out, &QUACK, &[(0.0, 1.0), (0.3, 0.85), (0.27, 0.65), (0.25, 0.45)], r),
        ("hedgehog", What::Play) => out = sniffs(9, 0.08, 2100.0, r),
        ("hedgehog", _) => out = sniffs(6, 0.13, 1700.0, r),
        _ => {
            let mut x = rush(0.5, &[(0.0, 0.0), (0.2, 0.8), (0.5, 0.35), (1.0, 0.0)], &[(0.0, 1500.0), (1.0, 800.0)], 1100.0, r);
            soften(&mut x, 2600.0);
            put(&mut out, 0.0, &x, 0.9);
            if what != What::Happy {
                many(&mut out, &TURTLE, &[(0.5, 0.9)], r);
            }
        }
    }
    out
}
/// How loud, next to the others: a tortoise does not shout.
fn strength(kind: &str, what: What) -> f32 {
    match (kind, what) {
        ("dog" | "rabbit" | "hedgehog", What::Eat) => 0.42,
        ("turtle", What::Eat) => 0.26,
        (_, What::Eat) => 0.32,
        ("cat", What::Happy) => 0.42,
        ("cat", What::Call) => 0.36,
        ("rabbit", What::Play) | ("duck", What::Happy) => 0.3,
        ("dog" | "penguin" | "duck" | "fox", What::Call | What::Play) => 0.5,
        ("rabbit", What::Happy) => 0.22,
        ("rabbit", What::Call) => 0.6,
        ("hedgehog", _) => 0.28,
        ("turtle", _) => 0.24,
        _ => 0.42,
    }
}

/// Samples as aplay takes them: the room around it, no rumble, the right loudness.
pub fn finish(mut x: Vec<f32>, loud: f32, room: f32) -> Vec<u8> {
    let tail = RATE / 6;
    let dry = x.len();
    x.resize(dry + tail, 0.0);
    // walls near by, and a little of the rest of the room
    let mut out = x.clone();
    for (ms, k) in [(7.3, 0.22), (13.1, -0.16), (19.7, 0.13), (31.0, 0.1), (43.0, -0.07), (61.0, 0.05), (83.0, 0.035)] {
        let d = (ms * RATE as f32 / 1000.0) as usize;
        let mut low = 0.0;
        for i in d..out.len() {
            low += (x[i - d] - low) * 0.45;
            out[i] += low * k * room;
        }
    }
    let (mut slow, k) = (0.0, 1.0 - (-TAU * 45.0 * DT).exp());
    for v in out.iter_mut() {
        slow += (*v - slow) * k;
        *v -= slow;
    }
    let peak = out.iter().fold(1e-6f32, |a, v| a.max(v.abs()));
    fade(&mut out, 0.0005, 0.03);
    out.iter().map(|v| (((v / peak * 1.25).tanh() / 0.848 * loud).clamp(-1.0, 1.0) * 32000.0) as i16).flat_map(|s| s.to_le_bytes()).collect()
}

/// An animal's voice, 16 bits, one channel.
pub fn voice(kind: &str, what: What) -> Vec<u8> {
    let mut r = Rng(Dice::new());
    let x = heard(kind, what, &mut r);
    // (the rough ones close by: in a large room they would hoot again)
    let near = matches!((kind, what), ("cat", What::Call) | ("dog" | "fox", What::Call | What::Play) | ("duck", _) | ("rabbit", What::Play) | ("dog" | "rabbit" | "hedgehog" | "turtle", What::Eat));
    finish(x, strength(kind, what), if near { 0.3 } else { 1.0 })
}
/// The same, and heard. (Made aside: the desktop does not wait for it.)
pub fn speak(kind: &'static str, what: What) {
    std::thread::spawn(move || crate::more::play_sound(voice(kind, what)));
}
pub fn make_noise(what: &'static str) {
    std::thread::spawn(move || crate::more::play_sound(noise(what)));
}
/// The other noises: "wood" a ladder that is put up, "step" a foot on a rung,
/// "land" feet on the ground, "ball".
pub fn noise(what: &str) -> Vec<u8> {
    let mut r = Rng(Dice::new());
    let k = r.near(0.08);
    let (x, loud) = match what {
        "wood" => {
            let mut x = struck(&[(410.0 * k, 0.02, 0.9), (980.0 * k, 0.011, 0.6), (1870.0 * k, 0.006, 0.4)], 0.05, 0.5, &mut r);
            let y = struck(&[(470.0 * k, 0.016, 0.8), (1120.0 * k, 0.009, 0.5)], 0.05, 0.4, &mut r);
            put(&mut x, 0.09, &y, 0.6);
            (x, 0.3)
        }
        "step" => (struck(&[(560.0 * k, 0.009, 0.8), (1310.0 * k, 0.005, 0.5)], 0.05, 0.4, &mut r), 0.13),
        // (two short tones, the second higher)
        "coin" => {
            let mut x = struck(&[(1175.0 * k, 0.03, 0.5), (2350.0 * k, 0.015, 0.2)], 0.0, 0.0, &mut r);
            let y = struck(&[(1760.0 * k, 0.07, 0.5), (3520.0 * k, 0.03, 0.15)], 0.0, 0.0, &mut r);
            put(&mut x, 0.06, &y, 1.0);
            (x, 0.2)
        }
        "ball" => (struck(&[(150.0 * k, 0.03, 1.0), (310.0 * k, 0.018, 0.4), (820.0 * k, 0.006, 0.25)], 0.5, 0.2, &mut r), 0.26),
        _ => (stamp(&mut r), 0.38),
    };
    finish(x, loud, 0.8)
}

/// A sound as a file (for the tests, and the website's).
pub fn wav(d: &[u8]) -> Vec<u8> {
    let n = d.len() as u32;
    let mut v = b"RIFF".to_vec();
    v.extend((36 + n).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend([1u8, 0, 1, 0]);
    v.extend((RATE as u32).to_le_bytes());
    v.extend((RATE as u32 * 2).to_le_bytes());
    v.extend([2u8, 0, 16, 0]);
    v.extend(b"data");
    v.extend(n.to_le_bytes());
    v.extend(d);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(d: &[u8]) -> Vec<f32> {
        d.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
    }
    fn power(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }
    /// How often it repeats itself (Hz), between two pitches.
    fn pitch(x: &[f32], lo: f32, hi: f32) -> f32 {
        let like = |d: usize| x.iter().zip(&x[d..]).map(|(a, b)| a * b).sum::<f32>() / (x.len() - d) as f32;
        let d = (RATE as f32 / hi) as usize..(RATE as f32 / lo) as usize;
        RATE as f32 / d.map(|d| (d, like(d))).fold((1, f32::MIN), |a, b| if b.1 > a.1 * 1.02 { b } else { a }).0 as f32
    }

    #[test]
    fn every_animal_is_heard() {
        for k in crate::pets::KINDS {
            for what in [What::Call, What::Happy, What::Eat, What::Play] {
                for _ in 0..4 {
                    let x = samples(&voice(k.id, what));
                    let t = x.len() as f32 * DT;
                    let peak = x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
                    assert!((0.3..3.3).contains(&t) && (0.1..0.75).contains(&peak), "{} {:?}: {} s, {}", k.id, what, t, peak);
                    assert!(power(&x) > 0.004 && x[x.len() - 1].abs() < 0.01 && x[0].abs() < 0.05, "{} {:?}: {}", k.id, what, power(&x));
                }
                // never twice the same
                assert_ne!(voice(k.id, what), { std::thread::sleep(std::time::Duration::from_millis(2)); voice(k.id, what) });
            }
        }
        for n in ["wood", "step", "ball", "land", "coin"] {
            let x = samples(&noise(n));
            assert!(power(&x) > 0.001 && x.len() < RATE, "{}", n);
        }
    }

    #[test]
    fn they_have_the_right_pitch() {
        let part = |k: &str, w: What, a: f32, b: f32| { let x = samples(&voice(k, w)); x[(a * x.len() as f32) as usize..(b * x.len() as f32) as usize].to_vec() };
        // a meow goes up and down again
        let (a, b, c) = (pitch(&part("cat", What::Call, 0.03, 0.09), 330.0, 600.0), pitch(&part("cat", What::Call, 0.2, 0.28), 330.0, 600.0), pitch(&part("cat", What::Call, 0.58, 0.66), 300.0, 600.0));
        assert!((450.0..550.0).contains(&b) && a < b && c < b, "{} {} {}", a, b, c);
        // no owls: hardly anything of a bark, a quack or a yip is a low tone
        for k in ["dog", "duck", "fox"] {
            let x = samples(&voice(k, What::Call));
            let mut low = x.clone();
            soften(&mut low, 220.0);
            assert!(power(&low) < 0.25 * power(&x), "{} hoots: {} of {}", k, power(&low), power(&x));
        }
        // and no knocking on tables when they eat
        for k in ["dog", "rabbit", "hedgehog", "turtle"] {
            let x = samples(&voice(k, What::Eat));
            let mut low = x.clone();
            soften(&mut low, 220.0);
            assert!(power(&low) < 0.15 * power(&x), "{} knocks: {} of {}", k, power(&low), power(&x));
        }
        // purring: about 26 beats a second
        let x: Vec<f32> = part("cat", What::Happy, 0.1, 0.3).chunks(20).map(power).collect();
        let mean = x.iter().sum::<f32>() / x.len() as f32;
        let x: Vec<f32> = x.iter().map(|v| v - mean).collect();
        let like = |d: usize| x.iter().zip(&x[d..]).map(|(a, b)| a * b).sum::<f32>();
        let d = (30..60).max_by(|a, b| like(*a).total_cmp(&like(*b))).unwrap();
        let beats = RATE as f32 / 20.0 / d as f32;
        assert!((22.0..32.0).contains(&beats), "{}", beats);
    }
}
