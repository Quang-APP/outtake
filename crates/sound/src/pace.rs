//! Faster and slower without changing how high a voice sounds: short pieces are laid over each other where they fit best.
const PIECE: usize = 1440;
const SEEK: usize = 480;

/// Takes pairs of samples at one pace and gives them back at another.
pub struct Pace { have: Vec<f32>, /// Where the next piece should be taken from, in pairs.
    at: f64, tail: Vec<f32>, out: Vec<f32>, first: bool }
impl Default for Pace { fn default() -> Self { Self::new() } }
impl Pace {
    pub fn new() -> Pace { Pace { have: vec![], at: 0.0, tail: vec![0.0; PIECE], out: vec![], first: true } }
    pub fn clear(&mut self) { *self = Pace::new(); }
    /// Fills `out`. `more` brings that many pairs of the original.
    pub fn run(&mut self, rate: f32, out: &mut [f32], more: &mut dyn FnMut(&mut [f32])) {
        let hop = PIECE / 2;
        while self.out.len() < out.len() {
            let need = (self.at.max(0.0) as usize + SEEK + PIECE + 1) * 2;
            if self.have.len() < need { let was = self.have.len(); self.have.resize(need + 2048, 0.0); more(&mut self.have[was..]); }
            // The place near the wanted one that goes on most like what was heard last.
            let want = self.at.max(0.0) as usize;
            let mut best = want;
            if !self.first && (rate - 1.0).abs() > 0.005 {
                let lo = want.saturating_sub(SEEK / 2);
                let score = |s: usize, step: usize| { let (mut c, mut e) = (0f32, 1e-6f32); let mut i = 0; while i < hop { let a = self.have[(s + i) * 2] + self.have[(s + i) * 2 + 1]; let b = self.tail[i * 2] + self.tail[i * 2 + 1]; c += a * b; e += a * a; i += step; } c / e.sqrt() };
                let mut top = f32::MIN;
                let mut s = lo;
                while s <= lo + SEEK { let v = score(s, 8); if v > top { top = v; best = s; } s += 8; }
                let (a, b) = (best.saturating_sub(8), best + 8);
                top = f32::MIN;
                for s in a..=b { let v = score(s, 3); if v > top { top = v; best = s; } }
            }
            for i in 0..hop {
                let w = 0.5 - 0.5 * (std::f32::consts::PI * (i as f32 + 0.5) / hop as f32).cos();
                for c in 0..2 { let x = self.have[(best + i) * 2 + c]; self.out.push(if self.first { x } else { self.tail[i * 2 + c] * (1.0 - w) + x * w }); }
            }
            self.tail.copy_from_slice(&self.have[(best + hop) * 2..(best + hop) * 2 + PIECE]);
            self.first = false;
            self.at += hop as f64 * rate as f64;
            let gone = (self.at as usize).saturating_sub(SEEK);
            if gone > 4096 { self.have.drain(..(gone * 2).min(self.have.len())); self.at -= gone as f64; }
        }
        out.copy_from_slice(&self.out[..out.len()]);
        self.out.drain(..out.len());
    }
}
