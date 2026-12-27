//! Records the screen, the sounds and the camera, each into a track of its own, at a steady number of pictures a second.
pub mod cam;
pub mod cpu;
pub mod disk;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod run;
pub mod still;
#[cfg(windows)]
pub mod win;
pub use run::{Do, Done, Recorder, State};

use outtake_ff::{Codec, Raw};
use std::{path::PathBuf, sync::Arc, time::Instant};

/// What can be recorded.
#[derive(Clone, PartialEq, Debug)]
pub enum Source { /// The desktop itself asks what to show, and remembers the answer under this word.
    Ask(Option<String>), Screen(u64), Window(u64), /// Moving stripes, for trying things out.
    Test(u32, u32), /// Something that PipeWire has already, by its number.
    Node(u32) }
#[derive(Clone, PartialEq, Debug)]
pub struct Place { pub source: Source, pub name: String, pub w: u32, pub h: u32 }

#[derive(Clone, PartialEq, Debug)]
pub struct Order {
    pub source: Source, /// Only this part: left, top, width, height.
    pub crop: Option<[u32; 4]>, pub fps: i32, /// No higher than this many lines.
    pub high: Option<u32>, pub codec: Codec, /// 0 best, 51 worst.
    pub look: u8, pub game: bool, pub talk: bool, pub mic: Option<String>, pub cam: Option<String>, /// Seconds that can be kept after the fact; 0 for none.
    pub again: u32, pub pointer: bool, pub keys: bool, pub folder: PathBuf,
}
impl Default for Order { fn default() -> Order { Order { source: Source::Screen(0), crop: None, fps: 60, high: None, codec: Codec::H264, look: 21, game: true, talk: true, mic: Some(String::new()), cam: None, again: 0, pointer: true, keys: false, folder: PathBuf::new() } } }

/// One picture, ready for the encoder.
pub struct Shot { pub raw: Arc<Raw>, pub at: Instant, /// Where the pointer is, 0 to 1.
    pub pointer: Option<(f32, f32)> }
/// How the pictures come, once that is known.
#[derive(Clone)]
pub struct Ready { pub w: usize, pub h: usize, /// The pictures stay on the card and come out of this.
    pub pool: Option<Arc<outtake_ff::Pool>>, /// In a few words, for whoever wonders.
    pub way: String }
/// Where a source puts its pictures.
pub trait Sink: Send + Sync {
    fn ready(&self, r: Ready);
    fn shot(&self, s: Shot);
    /// It ended by itself: the window was closed, or the person said no.
    fn gone(&self, why: String);
    /// A word to be remembered for next time.
    fn token(&self, _: String) {}
}
pub struct Plan { pub fps: i32, pub high: Option<u32>, pub crop: Option<[u32; 4]>, pub pointer: bool, /// Where the encoder would like them best.
    pub card: Option<outtake_ff::Card> }
/// Stops the source when dropped.
pub struct Running(#[allow(dead_code)] pub Box<dyn std::any::Any + Send>);

/// The size of the film: even numbers, no higher than wanted.
pub fn fit(w: u32, h: u32, high: Option<u32>) -> (usize, usize) {
    let short = w.min(h).max(1);
    let k = high.map_or(1.0, |m| (m as f64 / short as f64).min(1.0));
    let e = |x: u32| ((x as f64 * k / 2.0).round() as usize * 2).max(16);
    (e(w), e(h))
}
/// Whether the desktop asks by itself what to record, as on Wayland.
pub fn asks() -> bool { cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() }
/// The screens and windows to choose from.
pub fn places() -> Vec<Place> {
    #[cfg(target_os = "linux")]
    { if asks() { vec![] } else { linux::x11::places().unwrap_or_default() } }
    #[cfg(windows)]
    { win::places() }
    #[cfg(not(any(windows, target_os = "linux")))]
    { vec![] }
}
pub fn start(s: &Source, p: Plan, sink: Arc<dyn Sink>) -> Result<Running, String> {
    match s {
        Source::Test(w, h) => cpu::stripes(*w, *h, p, sink),
        #[cfg(target_os = "linux")]
        Source::Node(n) => linux::pw::start(None, *n, p, sink),
        #[cfg(target_os = "linux")]
        Source::Ask(t) => linux::portal::start(t.clone(), p, sink),
        #[cfg(target_os = "linux")]
        Source::Screen(n) | Source::Window(n) => linux::x11::start(matches!(s, Source::Window(_)), *n, p, sink),
        #[cfg(windows)]
        Source::Screen(n) | Source::Window(n) => win::start(matches!(s, Source::Window(_)), *n, p, sink),
        #[allow(unreachable_patterns)]
        _ => Err("not on this system".into()),
    }
}
