//! What can be done to a sound while it plays. Every effect keeps what it needs from one piece to the next.
use crate::{RATE, db, pace::Pace};
use outtake_core::{Fx, T};
use std::f32::consts::{PI, TAU};

/// A filter of the usual kind: two numbers of memory for each side.
#[derive(Clone, Default)]
pub struct Biquad { b: [f32; 3], a: [f32; 2], z: [[f32; 2]; 2], key: (u8, f32, f32, f32) }
impl Biquad {
    fn put(&mut self, kind: u8, hz: f32, q: f32, gain: f32) {
        if self.key == (kind, hz, q, gain) && kind != 0 { return; }
        self.key = (kind, hz, q, gain);
        let w = TAU * hz.clamp(10.0, 22_000.0) / RATE as f32;
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q);
        let g = 10f32.powf(gain / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            1 => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            2 => ((1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            3 => (1.0 + al * g, -2.0 * c, 1.0 - al * g, 1.0 + al / g, -2.0 * c, 1.0 - al / g),
            4 => { let r = 2.0 * g.sqrt() * al; (g * ((g + 1.0) - (g - 1.0) * c + r), 2.0 * g * ((g - 1.0) - (g + 1.0) * c), g * ((g + 1.0) - (g - 1.0) * c - r), (g + 1.0) + (g - 1.0) * c + r, -2.0 * ((g - 1.0) + (g + 1.0) * c), (g + 1.0) + (g - 1.0) * c - r) }
            _ => { let r = 2.0 * g.sqrt() * al; (g * ((g + 1.0) + (g - 1.0) * c + r), -2.0 * g * ((g - 1.0) + (g + 1.0) * c), g * ((g + 1.0) + (g - 1.0) * c - r), (g + 1.0) - (g - 1.0) * c + r, 2.0 * ((g - 1.0) - (g + 1.0) * c), (g + 1.0) - (g - 1.0) * c - r) }
        };
        self.b = [b0 / a0, b1 / a0, b2 / a0];
        self.a = [a1 / a0, a2 / a0];
    }
    pub fn low(&mut self, hz: f32, q: f32) -> &mut Self { self.put(1, hz, q, 0.0); self }
    pub fn high(&mut self, hz: f32, q: f32) -> &mut Self { self.put(2, hz, q, 0.0); self }
    pub fn bell(&mut self, hz: f32, q: f32, gain: f32) -> &mut Self { self.put(3, hz, q, gain); self }
    pub fn low_shelf(&mut self, hz: f32, gain: f32) -> &mut Self { self.put(4, hz, 0.7, gain); self }
    pub fn high_shelf(&mut self, hz: f32, gain: f32) -> &mut Self { self.put(5, hz, 0.7, gain); self }
    pub fn run(&mut self, x: &mut [f32]) { for p in x.chunks_exact_mut(2) { for (c, s) in p.iter_mut().enumerate() { let z = &mut self.z[c]; let y = self.b[0] * *s + z[0]; z[0] = self.b[1] * *s - self.a[0] * y + z[1]; z[1] = self.b[2] * *s - self.a[1] * y; *s = y; } } }
}
/// Quiet parts louder and loud ones quieter.
#[derive(Default)]
struct Press { env: f32 }
impl Press {
    fn run(&mut self, x: &mut [f32], from: f32, ratio: f32, up: f32) {
        for p in x.chunks_exact_mut(2) {
            let l = p[0].abs().max(p[1].abs());
            self.env += (l - self.env) * if l > self.env { 0.004 } else { 0.0001 };
            let d = 20.0 * self.env.max(1e-6).log10();
            let g = if d > from { (from - d) * (1.0 - 1.0 / ratio) } else { 0.0 } + up;
            let g = 10f32.powf(g / 20.0);
            p[0] *= g; p[1] *= g;
        }
    }
}
struct Clean { d: [Box<nnnoiseless::DenoiseState<'static>>; 2], wait: Vec<f32>, done: Vec<f32> }
/// A room made of echoes of different length.
struct Room { comb: Vec<(Vec<f32>, usize, f32)>, pass: Vec<(Vec<f32>, usize)> }
impl Room {
    fn new() -> Room { let c = [1557, 1617, 1491, 1422, 1277, 1356, 1188, 1116]; Room { comb: [0, 23].iter().flat_map(|o| c.iter().map(move |n| (vec![0.0; n + o], 0, 0.0))).collect(), pass: [0, 23].iter().flat_map(|o| [225, 556, 441, 341].iter().map(move |n| (vec![0.0; n + o], 0))).collect() } }
    fn run(&mut self, x: &mut [f32], size: f32, wet: f32) {
        let back = 0.7 + 0.28 * size;
        for p in x.chunks_exact_mut(2) {
            let i = (p[0] + p[1]) * 0.015;
            for side in 0..2 {
                let mut o = 0.0;
                for (b, at, z) in &mut self.comb[side * 8..side * 8 + 8] { let y = b[*at]; *z = y * 0.8 + *z * 0.2; b[*at] = i + *z * back; *at = (*at + 1) % b.len(); o += y; }
                for (b, at) in &mut self.pass[side * 4..side * 4 + 4] { let y = b[*at]; b[*at] = o + y * 0.5; *at = (*at + 1) % b.len(); o = y - o; }
                p[side] = p[side] * (1.0 - wet * 0.4) + o * wet * 3.0;
            }
        }
    }
}

/// One effect at work.
#[derive(Default)]
pub struct Work { f: [Biquad; 4], press: Press, clean: Option<Clean>, room: Option<Room>, line: Vec<f32>, at: usize, phase: f32, pace: Option<Pace>, open: f32, hold: usize, over: Vec<f32>, frac: f64 }
impl Work {
    /// How many samples later it comes out.
    pub fn delay(kind: &str) -> usize { if kind == "denoise" { 480 } else { 0 } }
    pub fn run(&mut self, f: &Fx, t: T, x: &mut [f32]) {
        let v = |i: usize| f.p.get(i).map_or(0.0, |a| a.at(t));
        match f.kind.as_str() {
            "denoise" => {
                let c = self.clean.get_or_insert_with(|| Clean { d: [nnnoiseless::DenoiseState::new(), nnnoiseless::DenoiseState::new()], wait: vec![], done: vec![0.0; 960] });
                c.wait.extend_from_slice(x);
                let k = v(0);
                while c.wait.len() >= 960 {
                    let mut o = [0f32; 960];
                    for s in 0..2 {
                        let i: Vec<f32> = (0..480).map(|n| c.wait[n * 2 + s] * 32768.0).collect();
                        let mut r = [0f32; 480];
                        c.d[s].process_frame(&mut r, &i);
                        for n in 0..480 { o[n * 2 + s] = (r[n] * k + i[n] * (1.0 - k)) / 32768.0; }
                    }
                    c.wait.drain(..960);
                    c.done.extend_from_slice(&o);
                }
                let n = x.len().min(c.done.len());
                x[..n].copy_from_slice(&c.done[..n]);
                x[n..].fill(0.0);
                c.done.drain(..n);
            }
            "voice" => { let k = v(0); self.f[0].high(85.0, 0.7).run(x); self.f[1].bell(260.0, 1.0, -3.5 * k).run(x); self.f[2].bell(3600.0, 0.8, 4.5 * k).run(x); self.f[3].high_shelf(9500.0, 3.0 * k).run(x); self.press.run(x, -22.0, 1.0 + 2.0 * k, 5.0 * k); }
            "level" => { let k = v(0); self.press.run(x, -28.0, 1.0 + 5.0 * k, 10.0 * k); }
            "gate" => { let lim = db(v(0)); for p in x.chunks_exact_mut(2) { let l = p[0].abs().max(p[1].abs()); if l > lim { self.hold = 7200; } else { self.hold = self.hold.saturating_sub(1); } let to = if self.hold > 0 { 1.0 } else { 0.0 }; self.open += (to - self.open) * if to > self.open { 0.01 } else { 0.0006 }; p[0] *= self.open; p[1] *= self.open; } }
            "eq" => { self.f[0].low_shelf(180.0, v(0)).run(x); self.f[1].bell(1200.0, 0.7, v(1)).run(x); self.f[2].high_shelf(5200.0, v(2)).run(x); }
            "lowpass" => { let h = v(0); self.f[0].low(h, 0.7).run(x); self.f[1].low(h, 0.7).run(x); }
            "highpass" => { let h = v(0); self.f[0].high(h, 0.7).run(x); self.f[1].high(h, 0.7).run(x); }
            "radio" => { let k = v(0); let dry = x.to_vec(); self.f[0].high(420.0, 0.8).run(x); self.f[1].low(2900.0, 0.8).run(x); self.f[2].bell(1500.0, 1.2, 7.0).run(x); for (s, d) in x.iter_mut().zip(dry) { *s = (*s * 3.2).tanh() * 0.6 * k + d * (1.0 - k); } }
            "pitch" => {
                // First longer or shorter, then faster or slower again.
                let r = 2f32.powf(v(0) / 12.0);
                self.over.extend_from_slice(x);
                let p = self.pace.get_or_insert_with(Pace::new);
                let n = x.len() / 2;
                let want = (n as f32 * r).ceil() as usize + 2;
                let over = &mut self.over;
                let mut mid = vec![0.0; want * 2];
                let mut used = 0;
                p.run(1.0 / r, &mut mid, &mut |b| { let k = b.len().min(over.len() - used); b[..k].copy_from_slice(&over[used..used + k]); b[k..].fill(0.0); used += k; });
                over.drain(..used);
                for i in 0..n { let s = i as f64 * r as f64 + self.frac; let j = (s as usize).min(want - 2); let u = (s - j as f64) as f32; for c in 0..2 { x[i * 2 + c] = mid[j * 2 + c] * (1.0 - u) + mid[(j + 1) * 2 + c] * u; } }
            }
            "robot" => { let (k, hz) = (v(0), v(1)); for p in x.chunks_exact_mut(2) { self.phase = (self.phase + hz / RATE as f32).fract(); let m = (self.phase * TAU).sin(); let s = if m > 0.0 { 1.0 } else { -1.0 }; let m = m * 0.6 + s * 0.4; for c in p { *c = *c * (1.0 - k) + *c * m * k * 1.5; } } }
            "crush" => { let k = v(0); let g = 1.0 + k * k * 60.0; let st = 2f32.powf(14.0 - k * 9.5); self.f[0].low_shelf(140.0, 14.0 * k).run(x); for s in x.iter_mut() { let y = (*s * g).clamp(-1.0, 1.0); *s = (y * st).round() / st * (1.0 - 0.3 * k); } }
            "echo" => { let n = RATE * 2; if self.line.len() != n * 2 { self.line = vec![0.0; n * 2]; self.at = 0; } let d = ((v(0) / 1000.0 * RATE as f32) as usize).clamp(1, n - 1); let (b, w) = (v(1) * 0.92, v(2)); for p in x.chunks_exact_mut(2) { let j = (self.at + n - d) % n; for (c, s) in p.iter_mut().enumerate() { let y = self.line[j * 2 + c]; self.line[self.at * 2 + c] = *s + y * b; *s += y * w; } self.at = (self.at + 1) % n; } }
            "reverb" => self.room.get_or_insert_with(Room::new).run(x, v(0), v(1)),
            _ => {}
        }
    }
}
/// Keeps the whole mix from going over the top, without a crackle.
#[derive(Default)]
pub struct Lid { g: f32, line: Vec<f32> }
impl Lid {
    pub const DELAY: usize = 96;
    pub fn run(&mut self, x: &mut [f32]) {
        if self.line.is_empty() { self.line = vec![0.0; Self::DELAY * 2]; self.g = 1.0; }
        let mut all = std::mem::take(&mut self.line);
        all.extend_from_slice(x);
        for i in 0..x.len() / 2 {
            // It looks a little ahead, so it is down before the loud part comes.
            let p = all[i * 2..(i + Self::DELAY) * 2 + 2].iter().step_by(3).fold(0f32, |a, s| a.max(s.abs())).max(all[(i + Self::DELAY) * 2].abs()).max(all[(i + Self::DELAY) * 2 + 1].abs());
            let to = if p > 0.97 { 0.97 / p } else { 1.0 };
            self.g += (to - self.g) * if to < self.g { 0.06 } else { 0.00025 };
            for c in 0..2 { x[i * 2 + c] = (all[i * 2 + c] * self.g).clamp(-0.995, 0.995); }
        }
        self.line = all.split_off(x.len());
    }
}
pub fn sine(hz: f32, t: f32) -> f32 { (2.0 * PI * hz * t).sin() }
