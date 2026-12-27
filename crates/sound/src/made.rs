//! Sound effects made by arithmetic: nothing to license, nothing to download. Each is a few lines that say how it moves.
use crate::{RATE, effects::Biquad};
use std::f32::consts::TAU;

struct Rng(u32);
impl Rng { fn n(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 17; self.0 ^= self.0 << 5; self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0 } }
type Mono = Vec<f32>;
fn gen_(secs: f32, mut f: impl FnMut(f32) -> f32) -> Mono { (0..(secs * RATE as f32) as usize).map(|i| f(i as f32 / RATE as f32)).collect() }
/// A tone whose height may change: `hz` gives it for every moment.
fn tone(secs: f32, hz: impl Fn(f32) -> f32, shape: impl Fn(f32) -> f32, loud: impl Fn(f32) -> f32) -> Mono { let mut p = 0f32; gen_(secs, |t| { p = (p + hz(t) / RATE as f32).fract(); shape(p) * loud(t) }) }
fn sin(p: f32) -> f32 { (p * TAU).sin() }
fn tri(p: f32) -> f32 { 1.0 - 4.0 * (p - 0.5).abs() }
fn square(p: f32) -> f32 { if p < 0.5 { 0.7 } else { -0.7 } }
fn saw(p: f32) -> f32 { p * 2.0 - 1.0 }
fn noise(secs: f32, seed: u32, loud: impl Fn(f32) -> f32) -> Mono { let mut r = Rng(seed); gen_(secs, |t| r.n() * loud(t)) }
fn fall(t: f32, k: f32) -> f32 { (-t * k).exp() * (t * 900.0).min(1.0) }
fn add(a: &mut Mono, b: Mono, at: f32, k: f32) { let o = (at * RATE as f32) as usize; if a.len() < o + b.len() { a.resize(o + b.len(), 0.0); } for (i, x) in b.into_iter().enumerate() { a[o + i] += x * k; } }
/// Band after band, with a middle that may move.
fn band(x: Mono, hz: impl Fn(f32) -> f32, q: f32) -> Mono { let mut f = Biquad::default(); let mut g = Biquad::default(); let mut o = Vec::with_capacity(x.len()); for (n, c) in x.chunks(64).enumerate() { let h = hz(n as f32 * 64.0 / RATE as f32); let mut b: Vec<f32> = c.iter().flat_map(|s| [*s, 0.0]).collect(); f.high(h / q, 0.8).run(&mut b); g.low(h * q, 0.8).run(&mut b); o.extend(b.iter().step_by(2)); } o }
fn low(x: Mono, hz: impl Fn(f32) -> f32) -> Mono { let mut f = Biquad::default(); let mut o = Vec::with_capacity(x.len()); for (n, c) in x.chunks(64).enumerate() { let mut b: Vec<f32> = c.iter().flat_map(|s| [*s, 0.0]).collect(); f.low(hz(n as f32 * 64.0 / RATE as f32), 0.8).run(&mut b); o.extend(b.iter().step_by(2)); } o }
fn drive(x: Mono, k: f32) -> Mono { x.into_iter().map(|s| (s * k).tanh()).collect() }

fn midi(n: i32) -> f32 { 440.0 * 2f32.powf((n - 69) as f32 / 12.0) }
/// A note that is plucked and one that swells.
fn pluck(n: i32, secs: f32, k: f32, shape: fn(f32) -> f32) -> Mono { let hz = midi(n); tone(secs, move |_| hz, shape, move |t| fall(t, k) * ((secs - t) * 60.0).min(1.0)) }
fn swell(n: i32, secs: f32) -> Mono { let hz = midi(n); let a = tone(secs, move |t| hz * (1.0 + 0.0025 * (t * 5.1).sin()), tri, move |t| (t * 2.2).min(1.0) * ((secs - t) * 2.0).min(1.0)); let b = tone(secs, move |_| hz * 1.004, sin, move |t| (t * 1.6).min(1.0) * ((secs - t) * 2.0).min(1.0)); a.into_iter().zip(b).map(|(a, b)| a * 0.35 + b * 0.5).collect() }
fn kick() -> Mono { tone(0.32, |t| 46.0 + 130.0 * (-t * 38.0).exp(), sin, |t| fall(t, 9.0)) }
fn clap(seed: u32) -> Mono { let mut a = band(noise(0.16, seed, |t| fall(t, 26.0)), |_| 1700.0, 1.8); add(&mut a, band(noise(0.05, seed + 1, |t| fall(t, 90.0)), |_| 2200.0, 1.6), 0.0, 0.8); a }
fn hat(seed: u32) -> Mono { let mut l = 0.0; noise(0.05, seed, |t| fall(t, 85.0)).into_iter().map(|s| { let o = s - l; l = s; o * 0.5 }).collect() }
/// Comes back quieter, a few times: a little room for dry notes.
fn echoes(x: Mono, gap: f32, k: f32) -> Mono { let mut o = x.clone(); let mut g = k; for i in 1..5 { add(&mut o, x.clone(), gap * i as f32, g); g *= k; } o }
/// The end goes on at the start, so that the tune can be laid end to end.
fn ring(mut x: Mono, secs: f32) -> Mono { let n = (secs * RATE as f32) as usize; let rest = x.split_off(n.min(x.len())); for (i, s) in rest.into_iter().enumerate() { if i < n { x[i] += s; } } x.resize(n, 0.0); x }
/// Four chords, four bars each half: bass note and the notes above.
const SEA: [(i32, [i32; 4]); 4] = [(45, [57, 60, 64, 71]), (41, [57, 60, 65, 69]), (48, [55, 60, 64, 71]), (43, [55, 59, 62, 69])];
fn harbour() -> Mono {
    let bar = 60.0 / 84.0 * 4.0;
    let (mut pad, mut top, mut low_) = (vec![], vec![], vec![]);
    for b in 0..12 {
        let (bass, ch) = SEA[b % 4];
        let at = b as f32 * bar;
        for n in ch { add(&mut pad, swell(n, bar * 1.25), at, 0.16); }
        add(&mut low_, pluck(bass, bar, 1.1, tri), at, 0.5);
        if b >= 2 { for (i, k) in [0, 2, 1, 3, 2, 1, 3, 2].into_iter().enumerate() { if (b * 5 + i * 3) % 7 != 0 { add(&mut top, pluck(ch[k] + 12, 0.9, 5.0, sin), at + bar / 8.0 * i as f32, 0.24); } } }
        if b >= 4 { for i in 0..4 { add(&mut low_, kick(), at + bar / 4.0 * i as f32, if i % 2 == 0 { 0.42 } else { 0.0 }); if i % 2 == 1 { add(&mut low_, clap(300 + (b * 4 + i) as u32), at + bar / 4.0 * i as f32, 0.12); } } }
    }
    let mut x = pad;
    add(&mut x, echoes(top, bar / 8.0 * 3.0, 0.42), 0.0, 1.0);
    add(&mut x, low_, 0.0, 1.0);
    drive(ring(low(x, |_| 6500.0), bar * 12.0), 0.9)
}
fn run() -> Mono {
    let bar = 2.0;
    let chords: [(i32, [i32; 4]); 4] = [(36, [60, 64, 67, 72]), (43, [59, 62, 67, 71]), (45, [57, 60, 64, 69]), (41, [57, 60, 65, 69])];
    let tune = [72, 0, 76, 79, 0, 76, 74, 0, 74, 0, 71, 74, 0, 79, 0, 0, 72, 0, 76, 81, 0, 79, 76, 0, 77, 0, 76, 74, 72, 0, 74, 0];
    let mut x = vec![];
    for b in 0..16 {
        let (bass, ch) = chords[b % 4];
        let at = b as f32 * bar;
        for i in 0..8 { add(&mut x, pluck(bass + if i % 2 == 1 { 12 } else { 0 }, 0.24, 7.0, tri), at + 0.25 * i as f32, 0.62); }
        for i in 0..16 { if b >= 4 || i % 2 == 0 { add(&mut x, pluck(ch[i % 4], 0.12, 16.0, square), at + 0.125 * i as f32, 0.13); } }
        if b >= 4 { for i in 0..8 { let n = tune[(b % 4) * 8 + i]; if n > 0 { add(&mut x, pluck(n, 0.3, 6.0, square), at + 0.25 * i as f32, 0.27); } } }
        if b >= 2 { for i in 0..4 { add(&mut x, kick(), at + 0.5 * i as f32, if i % 2 == 0 { 0.9 } else { 0.0 }); if i % 2 == 1 { add(&mut x, clap(500 + (b * 4 + i) as u32), at + 0.5 * i as f32, 0.55); } } for i in 0..8 { add(&mut x, hat(700 + (b * 8 + i) as u32), at + 0.25 * i as f32 + 0.125, 0.5); } }
    }
    drive(ring(x, bar * 16.0), 1.1)
}
fn storm() -> Mono {
    let bar = 2.0;
    let roots = [38, 38, 34, 36];
    let mut x = vec![];
    for b in 0..16 {
        let r = roots[b % 4];
        let at = b as f32 * bar;
        let open = 350.0 + 1900.0 * (b as f32 / 15.0);
        for i in 0..16 { if [1, 0, 1, 1, 0, 1, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1][i] == 1 { let k = if i % 4 == 0 { 0.0 } else { 0.5 }; add(&mut x, low(pluck(r, 0.16, 9.0, saw), move |_| open), at + 0.125 * i as f32, 0.45 + 0.2 * k); } }
        for n in [r + 24, r + 31, r + 36] { add(&mut x, low(swell(n, bar * 1.1), |_| 2600.0), at, 0.11); }
        if b >= 2 { for i in 0..4 { add(&mut x, kick(), at + 0.5 * i as f32, 1.0); } }
        if b >= 4 { for i in [1, 3] { add(&mut x, clap(900 + (b * 4 + i) as u32), at + 0.5 * i as f32, 0.6); } for i in 0..4 { add(&mut x, hat(1100 + (b * 4 + i) as u32), at + 0.5 * i as f32 + 0.25, 0.8); } }
        if b >= 8 { for (i, n) in [0, 12, 7, 12, 10, 7, 3, 7].into_iter().enumerate() { add(&mut x, pluck(r + 36 + n, 0.3, 8.0, saw), at + 0.25 * i as f32, 0.1); } }
    }
    drive(ring(x, bar * 16.0), 1.3)
}

pub struct Made { pub id: &'static str, pub name: &'static str, pub group: &'static str, make: fn() -> Mono }
const fn m(id: &'static str, name: &'static str, group: &'static str, make: fn() -> Mono) -> Made { Made { id, name, group, make } }
pub const ALL: &[Made] = &[
    m("harbour", "Harbour lights", "Music", harbour),
    m("run", "Pixel run", "Music", run),
    m("storm", "Storm warning", "Music", storm),
    m("boom", "Deep boom", "Funny", || { let mut a = tone(2.2, |t| 58.0 + 90.0 * (-t * 26.0).exp(), sin, |t| fall(t, 2.0)); add(&mut a, low(noise(0.25, 7, |t| fall(t, 22.0)), |_| 900.0), 0.0, 0.7); add(&mut a, tone(1.4, |_| 87.0, sin, |t| fall(t, 3.2)), 0.0, 0.35); drive(a, 2.2) }),
    m("boing", "Boing", "Funny", || tone(0.95, |t| 210.0 + 130.0 * (t * 58.0).sin() * (-t * 2.4).exp() + 120.0 * t, |p| sin(p) * 0.8 + tri(p) * 0.3, |t| fall(t, 3.6))),
    m("pop", "Pop", "Funny", || tone(0.13, |t| 380.0 + 5200.0 * t, sin, |t| fall(t, 30.0))),
    m("bonk", "Bonk", "Funny", || { let mut a = tone(0.3, |t| 330.0 - 240.0 * t, tri, |t| fall(t, 17.0)); add(&mut a, tone(0.2, |_| 822.0, sin, |t| fall(t, 34.0)), 0.0, 0.6); add(&mut a, noise(0.02, 3, |t| fall(t, 200.0)), 0.0, 0.5); a }),
    m("squeak", "Squeaky toy", "Funny", || { let mut a = tone(0.17, |t| 1150.0 + 900.0 * (t * 14.0).sin(), |p| sin(p) * 0.6 + square(p) * 0.25, |t| (t * 60.0).min(1.0) * (1.0 - t / 0.17)); add(&mut a, tone(0.2, |t| 1650.0 - 1900.0 * t, |p| sin(p) * 0.6 + square(p) * 0.25, |t| (t * 60.0).min(1.0) * (1.0 - t / 0.2)), 0.2, 0.9); a }),
    m("fail", "Sad trombone", "Funny", || { let mut a = vec![]; for (i, (hz, l)) in [(311.1, 0.32), (293.7, 0.32), (277.2, 0.32), (261.6, 1.1)].into_iter().enumerate() { let v = tone(l, move |t| hz * (1.0 + if l > 1.0 { 0.028 * (t * 34.0).sin() - 0.05 * t } else { 0.006 * (t * 30.0).sin() }), saw, move |t| (t * 25.0).min(1.0) * ((l - t) * 14.0).min(1.0)); add(&mut a, band(v, |_| 620.0, 2.6), i as f32 * 0.36, 1.3); } a }),
    m("crickets", "Crickets", "Funny", || { let mut a = vec![]; for i in 0..5 { for k in 0..4 { add(&mut a, tone(0.045, |_| 4350.0, sin, |t| (t / 0.045 * std::f32::consts::PI).sin()), i as f32 * 0.55 + k as f32 * 0.06, 0.4); } } a }),
    m("scratch", "Record scratch", "Funny", || { let n = noise(0.55, 11, |t| if t < 0.55 { 1.0 } else { 0.0 }); let x = band(n, |t| 700.0 + 2600.0 * ((t * 17.0).sin().abs()), 1.7); let l = x.len() as f32; x.into_iter().enumerate().map(|(i, s)| s * 2.2 * (1.0 - i as f32 / l).sqrt() * (0.35 + 0.65 * ((i as f32 / RATE as f32) * 17.0).sin().abs())).collect() }),
    m("quack", "Quack", "Funny", || band(tone(0.22, |t| 265.0 - 260.0 * t, saw, |t| (t * 90.0).min(1.0) * (1.0 - t / 0.22)), |t| 1250.0 - 1700.0 * t, 1.5).into_iter().map(|s| s * 2.4).collect()),
    m("splat", "Splat", "Funny", || { let mut a = low(noise(0.32, 5, |t| fall(t, 13.0)), |t| 2600.0 * (-t * 12.0).exp() + 260.0); add(&mut a, tone(0.25, |t| 190.0 - 420.0 * t, sin, |t| fall(t, 16.0)), 0.0, 0.8); add(&mut a, band(noise(0.18, 9, |t| fall(t, 20.0)), |_| 1500.0, 1.8), 0.09, 0.7); a }),
    m("whoosh", "Whoosh", "Movement", || band(noise(0.55, 21, |t| (t / 0.55 * std::f32::consts::PI).sin().powi(2)), |t| 350.0 + 3300.0 * (t / 0.55 * std::f32::consts::PI).sin(), 1.9).into_iter().map(|s| s * 1.9).collect()),
    m("swish", "Quick swish", "Movement", || band(noise(0.22, 23, |t| (t / 0.22 * std::f32::consts::PI).sin().powi(2)), |t| 1500.0 + 24000.0 * t, 1.6).into_iter().map(|s| s * 2.0).collect()),
    m("riser", "Riser", "Movement", || { let mut a = band(noise(2.0, 25, |t| (t / 2.0).powi(2)), |t| 300.0 * 2f32.powf(t * 2.1), 1.6); add(&mut a, tone(2.0, |t| 110.0 * 2f32.powf(t * 1.5), saw, |t| (t / 2.0).powi(2) * 0.35), 0.0, 0.6); a }),
    m("drop", "Falling", "Movement", || tone(1.3, |t| 1500.0 * 2f32.powf(-t * 2.6), |p| sin(p) * 0.8, |t| (t * 30.0).min(1.0) * (1.0 - t / 1.3).sqrt())),
    m("stop", "Tape stop", "Movement", || tone(0.8, |t| 220.0 * (1.0 - t / 0.8).powf(1.4) + 12.0, |p| saw(p) * 0.4 + square(p) * 0.3, |t| (1.0 - t / 0.8).powf(0.4) * 0.8)),
    m("hit", "Hit", "Impact", || { let mut a = tone(0.35, |t| 60.0 + 190.0 * (-t * 45.0).exp(), sin, |t| fall(t, 11.0)); add(&mut a, low(noise(0.16, 31, |t| fall(t, 32.0)), |_| 3400.0), 0.0, 0.8); drive(a, 1.8) }),
    m("slam", "Heavy slam", "Impact", || { let mut a = tone(1.2, |t| 42.0 + 120.0 * (-t * 30.0).exp(), sin, |t| fall(t, 4.0)); add(&mut a, low(noise(0.9, 33, |t| fall(t, 7.0)), |t| 5200.0 * (-t * 8.0).exp() + 180.0), 0.0, 0.9); drive(a, 2.4) }),
    m("explosion", "Explosion", "Impact", || { let mut a = low(noise(1.9, 35, |t| fall(t, 2.4)), |t| 4200.0 * (-t * 3.2).exp() + 120.0); add(&mut a, tone(1.2, |t| 46.0 + 70.0 * (-t * 16.0).exp(), sin, |t| fall(t, 3.4)), 0.0, 0.9); drive(a, 2.6) }),
    m("snap", "Snap", "Impact", || band(noise(0.09, 37, |t| fall(t, 70.0)), |_| 2300.0, 1.5).into_iter().map(|s| s * 2.6).collect()),
    m("coin", "Coin", "Game", || { let mut a = tone(0.08, |_| 987.8, square, |t| (0.08 - t).min(0.01) * 100.0 * 0.6); add(&mut a, tone(0.5, |_| 1318.5, square, |t| 0.6 * fall(t, 7.0)), 0.08, 1.0); a }),
    m("jump", "Jump", "Game", || tone(0.26, |t| 260.0 + 1700.0 * t, square, |t| 0.55 * (1.0 - t / 0.26))),
    m("hurt", "Hurt", "Game", || tone(0.3, |t| 420.0 - 1000.0 * t + 90.0 * (t * 190.0).sin(), square, |t| 0.6 * (1.0 - t / 0.3))),
    m("laser", "Laser", "Game", || tone(0.28, |t| 1900.0 * (-t * 9.0).exp() + 130.0, saw, |t| 0.5 * fall(t, 8.0))),
    m("powerup", "Power up", "Game", || { let mut a = vec![]; for (i, n) in [0, 4, 7, 12, 16, 19, 24].into_iter().enumerate() { let hz = 392.0 * 2f32.powf(n as f32 / 12.0); add(&mut a, tone(0.11, move |_| hz, square, |t| 0.5 * (1.0 - t / 0.11)), i as f32 * 0.065, 1.0); } a }),
    m("over", "Game over", "Game", || { let mut a = vec![]; for (i, n) in [12, 8, 5, 0].into_iter().enumerate() { let hz = 220.0 * 2f32.powf(n as f32 / 12.0); let l = if n == 0 { 0.8 } else { 0.2 }; add(&mut a, tone(l, move |_| hz, square, move |t| 0.5 * (1.0 - t / l)), i as f32 * 0.21, 1.0); } a }),
    m("ding", "Ding", "Signals", || { let mut a = vec![]; for (k, g, d) in [(1.0, 0.7, 2.6), (2.76, 0.3, 4.0), (5.4, 0.16, 7.0)] { add(&mut a, tone(1.7, move |_| 1046.5 * k, sin, move |t| fall(t, d)), 0.0, g); } a }),
    m("correct", "Right!", "Signals", || { let mut a = tone(0.4, |_| 784.0, sin, |t| fall(t, 7.0)); add(&mut a, tone(0.7, |_| 1174.7, sin, |t| fall(t, 5.0)), 0.13, 0.9); a }),
    m("wrong", "Wrong!", "Signals", || { let mut a = tone(0.2, |_| 146.8, square, |t| (0.2 - t).min(0.02) * 32.0); add(&mut a, tone(0.42, |_| 138.6, square, |t| (0.42 - t).min(0.03) * 21.0), 0.26, 1.0); low(a, |_| 2400.0) }),
    m("click", "Click", "Signals", || { let mut a = noise(0.012, 41, |t| fall(t, 420.0)); add(&mut a, tone(0.03, |_| 2400.0, sin, |t| fall(t, 170.0)), 0.0, 0.6); a }),
    m("type", "Typing", "Signals", || { let mut a = vec![]; let mut r = Rng(43); let mut t = 0.0; for i in 0..14 { let k = 0.5 + 0.25 * r.n(); add(&mut a, band(noise(0.03, 100 + i, |t| fall(t, 190.0)), |_| 2700.0, 1.6), t, k * 2.2); t += 0.085 + 0.03 * r.n(); } a }),
    m("shutter", "Camera", "Signals", || { let mut a = band(noise(0.05, 45, |t| fall(t, 90.0)), |_| 3100.0, 1.7); add(&mut a, band(noise(0.06, 47, |t| fall(t, 70.0)), |_| 2100.0, 1.7), 0.09, 0.9); a.into_iter().map(|s| s * 2.2).collect() }),
    m("tick", "Clock", "Signals", || { let mut a = vec![]; for i in 0..6 { add(&mut a, tone(0.035, move |_| if i % 2 == 0 { 2100.0 } else { 1650.0 }, sin, |t| fall(t, 150.0)), i as f32 * 0.5, 0.8); } a }),
    m("roll", "Drum roll", "Signals", || { let mut a = vec![]; let mut r = Rng(49); let mut t = 0.0; let mut i = 0; while t < 1.8 { add(&mut a, band(noise(0.09, 200 + i, |t| fall(t, 40.0)), |_| 1500.0, 2.2), t, 0.35 + 0.35 * t); t += 0.047 + 0.004 * r.n(); i += 1; } add(&mut a, low(noise(1.3, 51, |t| fall(t, 4.0)), |_| 9000.0), 1.85, 0.8); add(&mut a, tone(0.4, |t| 60.0 + 110.0 * (-t * 40.0).exp(), sin, |t| fall(t, 9.0)), 1.85, 0.9); a }),
];
/// The finished sound as pairs, no louder than it should be, with a soft end.
pub fn make(id: &str) -> Option<Vec<f32>> {
    let mut x = (ALL.iter().find(|m| m.id == id)?.make)();
    let top = x.iter().fold(1e-6f32, |a, s| a.max(s.abs()));
    let n = x.len();
    let tail = (RATE / 200).min(n);
    for (i, s) in x.iter_mut().enumerate() { *s *= 0.8 / top * ((n - i) as f32 / tail as f32).min(1.0); }
    Some(x.into_iter().flat_map(|s| [s, s]).collect())
}
pub fn write(path: &std::path::Path, x: &[f32]) -> Result<(), String> {
    use outtake_ff::{Box_, Film, SoundOut, Voice};
    let e = |e: outtake_ff::Error| e.0;
    let mut a = SoundOut::open(Voice::Pcm).map_err(e)?;
    let mut f = Film::create(path, Box_::Wav).map_err(e)?;
    let s = f.sound(&a, "").map_err(e)?;
    f.begin().map_err(e)?;
    for p in a.push(x).map_err(e)? { f.write(s, p).map_err(e)?; }
    for p in a.end().map_err(e)? { f.write(s, p).map_err(e)?; }
    f.finish().map_err(e)
}
