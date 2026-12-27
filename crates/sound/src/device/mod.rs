//! Microphones and loudspeakers. Everything runs in steps of 10 ms at 48 kHz: one channel in, two channels out.

#[cfg(target_os = "linux")]
mod alsa;
#[cfg(target_os = "linux")]
mod pulse;
#[cfg(windows)]
mod wasapi;

/// One microphone or loudspeaker. The empty id stands for whatever the system uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Device { pub id: String, pub name: String }

/// A program on this computer, with everything it started itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Program { pub pid: u32, pub name: String }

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
    pub fn overhear(only: Option<Program>, f: Hear) -> Result<Running, String> { pulse::overhear(only, f) }
}
#[cfg(windows)]
mod here {
    use super::*;
    pub fn list(mic: bool) -> Vec<Device> { wasapi::list(mic).unwrap_or_default() }
    pub fn record(id: &str, f: Hear, gone: Gone) -> Result<Running, String> { wasapi::record(id, f, gone) }
    pub fn play(id: &str, f: Play, gone: Gone) -> Result<Running, String> { wasapi::play(id, f, gone) }
    pub fn overhear(only: Option<Program>, f: Hear) -> Result<Running, String> { wasapi::overhear(only, f) }
}
#[cfg(not(any(windows, target_os = "linux")))]
mod here {
    use super::*;
    pub fn list(_: bool) -> Vec<Device> { vec![] }
    pub fn record(_: &str, _: Hear, _: Gone) -> Result<Running, String> { Err("not on this system".into()) }
    pub fn play(_: &str, _: Play, _: Gone) -> Result<Running, String> { Err("not on this system".into()) }
    pub fn overhear(_: Option<Program>, _: Hear) -> Result<Running, String> { Err("not on this system".into()) }
}
/// The microphones (`mic`) or loudspeakers of this computer.
pub fn list(mic: bool) -> Vec<Device> { here::list(mic) }
/// Hands over 480 samples of one channel at a time.
pub fn record(id: &str, f: Hear, gone: Gone) -> Result<Running, String> { here::record(id, f, gone) }
/// Asks for 480 pairs of samples at a time.
pub fn play(id: &str, f: Play, gone: Gone) -> Result<Running, String> { here::play(id, f, gone) }
/// What the other programs of this computer play, without this one: 480 pairs of samples at a time. Or only one of them.
pub fn overhear(only: Option<Program>, f: Hear) -> Result<Running, String> { here::overhear(only, f) }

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
