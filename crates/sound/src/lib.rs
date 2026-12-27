//! Everything that is heard: mixing, effects, devices, and listening for silence, beats and loudness.
#[allow(clippy::all)]
pub mod device;
pub mod effects;
pub mod listen;
pub mod made;
pub mod mix;
pub mod pace;
pub const RATE: usize = 48_000;
/// Decibels to a factor.
pub fn db(x: f32) -> f32 { if x <= -59.5 { 0.0 } else { 10f32.powf(x / 20.0) } }
