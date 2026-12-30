//! Looks through a sound: how it is drawn, where nobody speaks, where the beat falls.
use crate::RATE;
use outtake_ff::Listener;
use std::path::Path;

/// The outline of a sound: for every hundredth of a second how loud it gets, 0 to 255.
pub const BINS: usize = 100;
pub fn outline(path: &Path, stream: usize, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
    let mut l = Listener::open(path, stream).ok()?;
    let step = RATE / BINS;
    let mut v = vec![];
    let mut b = vec![0f32; step * 2 * 50];
    loop {
        if stop() { return None; }
        let n = l.read(&mut b).ok()?;
        if n == 0 { break; }
        for c in b[..n * 2].chunks(step * 2) { let p = c.iter().fold(0f32, |a, x| a.max(x.abs())); v.push((p.min(1.0).powf(0.6) * 255.0) as u8); }
        if n * 2 < b.len() { break; }
    }
    Some(v)
}
/// Stretches in which it stays below a loudness, in seconds of the file. `least` is the shortest pause that counts, `room` stays before and after words.
pub fn silences(path: &Path, stream: usize, below: f32, least: f64, room: f64) -> Option<Vec<(f64, f64)>> {
    let mut l = Listener::open(path, stream).ok()?;
    let step = RATE / 50;
    let mut b = vec![0f32; step * 2];
    let lim = crate::db(below);
    let (mut out, mut from, mut i) = (vec![], None, 0usize);
    loop {
        let n = l.read(&mut b).ok()?;
        let loud = n > 0 && (b[..n * 2].iter().map(|x| x * x).sum::<f32>() / (n * 2) as f32).sqrt() > lim;
        let t = i as f64 / 50.0;
        if n == 0 || loud { if let Some(f) = from.take() { let (a, z) = (if f > 0.0 { f + room } else { f }, if n == 0 { t } else { t - room }); if z - a >= least { out.push((a, z)); } } if n == 0 { break; } } else if from.is_none() { from = Some(t); }
        i += 1;
    }
    Some(out)
}
/// The times of the beats, in seconds, and how many there are in a minute.
pub fn beats(path: &Path, stream: usize) -> Option<(f32, Vec<f64>)> {
    let mut l = Listener::open(path, stream).ok()?;
    const HOP: usize = 512;
    let rate = RATE as f32 / HOP as f32;
    let mut b = vec![0f32; HOP * 2];
    // How much louder it gets, low, middle and high apart.
    let mut low = [crate::effects::Biquad::default(), Default::default(), Default::default()];
    let mut last = [0f32; 3];
    let mut on = vec![];
    while let Ok(n) = l.read(&mut b) {
        if n < HOP { break; }
        let mut s = 0.0;
        for (k, last) in last.iter_mut().enumerate() {
            let mut x = b.clone();
            match k { 0 => { low[0].low(150.0, 0.7).run(&mut x) } 1 => { low[1].bell(900.0, 0.5, 6.0).run(&mut x) } _ => { low[2].high(4000.0, 0.7).run(&mut x) } }
            let e = (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32 + 1e-9).ln();
            s += (e - *last).clamp(0.0, 4.0) * [1.6, 0.6, 1.0][k];
            *last = e;
        }
        on.push(s);
    }
    if on.len() < 200 { return None; }
    let w = (rate * 0.5) as usize;
    let mut run: f32 = on[..w].iter().sum();
    let mean: Vec<f32> = (0..on.len()).map(|i| { if i + w < on.len() { run += on[i + w]; } if i > w { run -= on[i - w - 1]; } run / ((i + w).min(on.len()) - i.saturating_sub(w)).max(1) as f32 }).collect();
    let on: Vec<f32> = on.iter().zip(&mean).map(|(a, m)| (a - m).max(0.0)).collect();
    // The distance at which it is most like itself, preferring a walking pace.
    let part = &on[..on.len().min((rate * 90.0) as usize)];
    let score = |lag: f32| { let mut s = 0.0; for m in 1..=4 { let d = lag * m as f32; let (i, u) = (d as usize, d.fract()); if i + 1 >= part.len() { break; } let k: f32 = (0..part.len() - i - 1).map(|j| part[j] * (part[j + i] * (1.0 - u) + part[j + i + 1] * u)).sum(); s += k / (part.len() - i) as f32; } let bpm = 60.0 * rate / lag; s * (-0.5 * ((bpm / 120.0).log2() / 0.9).powi(2)).exp() };
    let mut best = (0.0, 0.0);
    let mut bpm = 60.0;
    while bpm < 200.0 { let lag = 60.0 * rate / bpm; let s = score(lag); if s > best.0 { best = (s, bpm); } bpm += 0.5; }
    if best.0 <= 1e-8 || best.1 <= 0.0 || !best.0.is_finite() { return None; }
    let c = best.1;
    for i in -10..=10 { let b = c + i as f32 * 0.05; let s = score(60.0 * rate / b); if s > best.0 { best = (s, b); } }
    let lag = 60.0 * rate / best.1;
    if !lag.is_finite() || lag <= 0.0 { return None; }
    // From beat to beat, always to the strongest moment near where the next one should be.
    let (mut cost, mut from) = (on.clone(), vec![usize::MAX; on.len()]);
    for i in 0..on.len() {
        let (a, z) = ((i as f32 - lag * 1.6).max(0.0) as usize, (i as f32 - lag * 0.6).max(0.0) as usize);
        let mut top = (0.0, usize::MAX);
        for (j, c) in cost.iter().enumerate().take(z).skip(a) { let d = ((i - j) as f32 / lag).ln(); let v = c - 9.0 * d * d; if v > top.0 { top = (v, j); } }
        if top.1 != usize::MAX { cost[i] = on[i] + top.0; from[i] = top.1; }
    }
    let tail = on.len().saturating_sub((lag as usize).saturating_mul(2));
    let mut i = (tail..on.len()).max_by(|a, b| cost[*a].total_cmp(&cost[*b]))?;
    let mut v = vec![];
    while i != usize::MAX { v.push(i); i = from[i]; }
    v.reverse();
    // What it only guessed at the end goes.
    let real = v.iter().map(|i| on[*i]).sum::<f32>() / v.len() as f32 * 0.5;
    while v.last().is_some_and(|i| on[*i] < real) { v.pop(); }
    let v = v.iter().map(|i| *i as f64 / rate as f64).collect();
    Some((best.1, v))
}
