//! Time is counted in units of which 240,000 make a second: every usual frame rate and every
//! sample of 48 kHz sound falls on a whole number.
use serde::{Deserialize, Serialize};

pub type T = i64;
pub const SEC: T = 240_000;
/// Units in one sample of sound.
pub const SAMPLE: T = 5;

pub fn secs(t: T) -> f64 { t as f64 / SEC as f64 }
pub fn from_secs(s: f64) -> T { (s * SEC as f64).round() as T }
pub fn us(t: T) -> i64 { (t as i128 * 25 / 6) as i64 }
pub fn from_us(u: i64) -> T { (u as i128 * 6 / 25) as T }
pub fn samples(t: T) -> i64 { t.div_euclid(SAMPLE) }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Fps { pub n: i32, pub d: i32 }
impl Fps {
    pub const fn new(n: i32) -> Fps { Fps { n, d: 1 } }
    pub fn f(self) -> f64 { self.n as f64 / self.d as f64 }
    /// The number of the picture on the screen at this time.
    pub fn frame(self, t: T) -> i64 { ((2 * t as i128 + 1) * self.n as i128).div_euclid(2 * self.d as i128 * SEC as i128) as i64 }
    pub fn time(self, frame: i64) -> T { let d = self.n as i128; ((frame as i128 * self.d as i128 * SEC as i128 + d / 2).div_euclid(d)) as T }
    pub fn one(self) -> T { self.time(1).max(1) }
    /// The nearest start of a picture.
    pub fn snap(self, t: T) -> T { let f = self.frame(t); let (a, b) = (self.time(f), self.time(f + 1)); if t - a <= b - t { a } else { b } }
    /// The usual rate that is closest to a measured one.
    pub fn near(f: f64) -> Fps {
        const ALL: [Fps; 9] = [Fps { n: 24000, d: 1001 }, Fps::new(24), Fps::new(25), Fps { n: 30000, d: 1001 }, Fps::new(30), Fps::new(50), Fps { n: 60000, d: 1001 }, Fps::new(60), Fps::new(120)];
        *ALL.iter().min_by(|a, b| (a.f() - f).abs().total_cmp(&(b.f() - f).abs())).unwrap()
    }
}
/// 1:02:03:04, the last being pictures. Hours only when there are any.
pub fn clock(t: T, fps: Fps) -> String {
    let whole = fps.f().round().max(1.0) as i64;
    let f = fps.frame(t.max(0));
    let (s, f) = (f / whole, f % whole);
    if s >= 3600 { format!("{}:{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60, f) } else { format!("{:02}:{:02}:{:02}", s / 60, s % 60, f) }
}
/// 1:02 or 1:02:03
pub fn short(t: T) -> String { let s = t.max(0) / SEC; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
