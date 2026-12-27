//! Microphones and loudspeakers. Everything runs in steps of 10 ms at 48 kHz: one channel in, two channels out.

#[cfg(target_os = "linux")]
mod alsa;
#[cfg(target_os = "linux")]
mod pulse;
#[cfg(windows)]
mod wasapi;

use std::collections::VecDeque;
/// One microphone or loudspeaker. The empty id stands for whatever the system uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Device { pub id: String, pub name: String }

/// A program on this computer, with everything it started itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Program { pub pid: u32, pub name: String }

/// Whose sound is meant.
#[derive(Clone, Debug, PartialEq)]
pub enum Whose { /// Every program but this one.
    All, Only(Program), /// Programs for talking with friends.
    Talk, /// Every program but this one and those for talking.
    Rest }
/// How programs for talking call themselves.
pub const TALK: &[&str] = &["discord", "vesktop", "webcord", "legcord", "armcord", "equibop", "dorion", "teamspeak", "ts3client", "mumble", "element", "signal", "zoom", "skype", "telegram", "zalo", "slack", "teams", "guilded", "raftmates", "revolt", "stoat"];
pub fn talks(name: &str) -> bool { let n = name.to_lowercase(); TALK.iter().any(|t| n.starts_with(t) || n.contains(&format!(".{t}")) || n.contains(&format!("{t}canary")) || n.contains(&format!("{t}ptb"))) }

/// A running device. It stops when this is dropped.
pub struct Running(#[allow(dead_code)] pub Box<dyn std::any::Any + Send>);

pub type Hear = Box<dyn FnMut(&[f32]) + Send>;
pub type Play = Box<dyn FnMut(&mut [f32]) + Send>;
/// Called once when a device goes away by itself, such as a headset pulled out.
pub type Gone = Box<dyn FnOnce(String) + Send>;

#[cfg(target_os = "linux")]
mod here {
    use super::*;
    pub fn list(mic: bool) -> Vec<Device> { pulse::list(mic).unwrap_or_default() }
    pub fn record(id: &str, f: Hear, gone: Gone) -> Result<Running, String> { if pulse::here() { pulse::record(id, None, 1, f, gone) } else { alsa::record(f, gone) } }
    pub fn play(id: &str, f: Play, gone: Gone) -> Result<Running, String> { if pulse::here() { pulse::play(id, f, gone) } else { alsa::play(f, gone) } }
    pub fn overhear(who: Whose, f: Hear) -> Result<Running, String> { pulse::overhear(who, f) }
}
#[cfg(windows)]
mod here {
    use super::*;
    pub fn list(mic: bool) -> Vec<Device> { wasapi::list(mic).unwrap_or_default() }
    pub fn record(id: &str, f: Hear, gone: Gone) -> Result<Running, String> { wasapi::record(id, f, gone) }
    pub fn play(id: &str, f: Play, gone: Gone) -> Result<Running, String> { wasapi::play(id, f, gone) }
    pub fn overhear(who: Whose, f: Hear) -> Result<Running, String> { wasapi::overhear(who, f) }
}
#[cfg(not(any(windows, target_os = "linux")))]
mod here {
    use super::*;
    pub fn list(_: bool) -> Vec<Device> { vec![] }
    pub fn record(_: &str, _: Hear, _: Gone) -> Result<Running, String> { Err("not on this system".into()) }
    pub fn play(_: &str, _: Play, _: Gone) -> Result<Running, String> { Err("not on this system".into()) }
    pub fn overhear(_: Whose, _: Hear) -> Result<Running, String> { Err("not on this system".into()) }
}
/// The microphones (`mic`) or loudspeakers of this computer.
pub fn list(mic: bool) -> Vec<Device> { here::list(mic) }
/// Hands over 480 samples of one channel at a time.
pub fn record(id: &str, f: Hear, gone: Gone) -> Result<Running, String> { here::record(id, f, gone) }
/// Asks for 480 pairs of samples at a time.
pub fn play(id: &str, f: Play, gone: Gone) -> Result<Running, String> { here::play(id, f, gone) }
/// What the other programs of this computer play, without this one: 480 pairs of samples at a time. Or only some of them.
pub fn overhear(who: Whose, f: Hear) -> Result<Running, String> { here::overhear(who, f) }

/// Takes sound from one clock to another. Two clocks never agree quite, so it runs a hair faster or slower, by how much is waiting; nobody can hear that, while a gap or a doubled bit would click.
pub struct Slide { q: VecDeque<[f32; 2]>, at: f64, on: bool, level: f64, want: usize }
impl Slide {
    /// `want`: how many pairs should be waiting, against hiccups.
    pub fn new(want: usize) -> Slide { Slide { q: VecDeque::new(), at: 0.0, on: false, level: want as f64, want } }
    pub fn push(&mut self, x: &[f32]) { self.q.extend(x.chunks_exact(2).map(|p| [p[0], p[1]])); let most = self.want * 6; if self.q.len() > most { let n = self.q.len() - self.want; self.q.drain(..n); self.level = self.want as f64; } }
    pub fn push_mono(&mut self, x: &[f32]) { self.q.extend(x.iter().map(|s| [*s, *s])); let most = self.want * 6; if self.q.len() > most { let n = self.q.len() - self.want; self.q.drain(..n); self.level = self.want as f64; } }
    pub fn pull(&mut self, out: &mut [f32]) {
        if !self.on { if self.q.len() < self.want { out.fill(0.0); return; } self.on = true; self.level = self.q.len() as f64; }
        self.level += (self.q.len() as f64 - self.level) * 0.01;
        let rate = 1.0 + ((self.level - self.want as f64) / self.want as f64 * 0.002).clamp(-0.003, 0.003);
        for o in out.chunks_exact_mut(2) {
            if self.q.len() < 4 { o.fill(0.0); self.on = false; continue; }
            let u = self.at as f32;
            for k in 0..2 { let (a, b, c, d) = (self.q[0][k], self.q[1][k], self.q[2][k], self.q[3][k]); o[k] = b + 0.5 * u * (c - a + u * (2.0 * a - 5.0 * b + 4.0 * c - d + u * (3.0 * (b - c) + d - a))); }
            self.at += rate;
            while self.at >= 1.0 { self.at -= 1.0; self.q.pop_front(); }
        }
    }
}

/// Cuts any stretch of samples into steps of the same length.
pub struct Steps { left: Vec<f32>, n: usize }
impl Steps {
    pub fn new(n: usize) -> Steps { Steps { left: Vec::with_capacity(n * 4), n } }
    pub fn add(&mut self, d: impl Iterator<Item = f32>, f: &mut dyn FnMut(&[f32])) {
        self.left.extend(d);
        let mut at = 0;
        while self.left.len() - at >= self.n { f(&self.left[at..at + self.n]); at += self.n; }
        self.left.drain(..at);
    }
}
