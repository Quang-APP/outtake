//! Numbers that may change over time.
use crate::T;
use serde::{Deserialize, Serialize};

/// How a value travels from one key to the next.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, Default)]
pub enum Ease { Hold, Line, #[default] Soft, /// Slow at first.
    In, /// Slow at the end.
    Out, /// Past the goal and back.
    Over, Bounce, Spring, /// The two handles of the curve, as in a browser: x1, y1, x2, y2.
    Curve([f32; 4]) }
impl Ease {
    pub const ALL: [Ease; 8] = [Ease::Line, Ease::Soft, Ease::In, Ease::Out, Ease::Over, Ease::Bounce, Ease::Spring, Ease::Hold];
    pub fn handles(self) -> Option<[f32; 4]> {
        Some(match self { Ease::Line => [0.33, 0.33, 0.67, 0.67], Ease::Soft => [0.4, 0.0, 0.2, 1.0], Ease::In => [0.55, 0.0, 0.9, 0.45], Ease::Out => [0.1, 0.55, 0.3, 1.0], Ease::Over => [0.34, 1.56, 0.64, 1.0], Ease::Curve(c) => c, _ => return None })
    }
    pub fn at(self, u: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        match self {
            Ease::Hold => if u < 1.0 { 0.0 } else { 1.0 },
            Ease::Line => u,
            Ease::Bounce => { let (n, d) = (7.5625, 2.75); if u < 1.0 / d { n * u * u } else if u < 2.0 / d { let u = u - 1.5 / d; n * u * u + 0.75 } else if u < 2.5 / d { let u = u - 2.25 / d; n * u * u + 0.9375 } else { let u = u - 2.625 / d; n * u * u + 0.984375 } }
            Ease::Spring => if u <= 0.0 || u >= 1.0 { u } else { 1.0 - (-6.5 * u).exp() * (u * std::f32::consts::TAU * 2.25).cos() * (1.0 - u * u * u) },
            _ => bezier(self.handles().unwrap(), u),
        }
    }
    /// Cuts a way in two at `u`; each half is a full way again. None where it can't be done exactly.
    pub fn split(self, u: f32) -> Option<(Ease, Ease)> {
        match self {
            Ease::Hold => Some((Ease::Hold, Ease::Hold)),
            Ease::Line => Some((Ease::Line, Ease::Line)),
            _ => {
                let h = self.handles()?;
                let s = param(h, u);
                let l = |a: [f32; 2], b: [f32; 2]| [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
                let (p0, p1, p2, p3) = ([0.0, 0.0], [h[0], h[1]], [h[2], h[3]], [1.0, 1.0]);
                let (a, b, c) = (l(p0, p1), l(p1, p2), l(p2, p3));
                let (d, e) = (l(a, b), l(b, c));
                let m = l(d, e);
                if m[0] < 1e-4 || m[0] > 1.0 - 1e-4 || m[1].abs() < 1e-4 || (1.0 - m[1]).abs() < 1e-4 { return None; }
                let n = |p: [f32; 2]| [p[0] / m[0], p[1] / m[1]];
                let r = |p: [f32; 2]| [(p[0] - m[0]) / (1.0 - m[0]), (p[1] - m[1]) / (1.0 - m[1])];
                let (a, d, e, c) = (n(a), n(d), r(e), r(c));
                Some((Ease::Curve([a[0], a[1], d[0], d[1]]), Ease::Curve([e[0], e[1], c[0], c[1]])))
            }
        }
    }
}
fn part(a: f32, b: f32, s: f32) -> f32 { let r = 1.0 - s; 3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s }
/// Where along the curve this moment lies.
fn param(h: [f32; 4], u: f32) -> f32 {
    let (x1, x2) = (h[0].clamp(0.0, 1.0), h[2].clamp(0.0, 1.0));
    let mut s = u;
    for _ in 0..6 {
        let e = part(x1, x2, s) - u;
        let r = 1.0 - s;
        let d = 3.0 * r * r * x1 + 6.0 * r * s * (x2 - x1) + 3.0 * s * s * (1.0 - x2);
        if d.abs() < 1e-4 { break; }
        s = (s - e / d).clamp(0.0, 1.0);
        if e.abs() < 1e-6 { return s; }
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 { s = (lo + hi) * 0.5; if part(x1, x2, s) < u { lo = s } else { hi = s } }
    s
}
fn bezier(h: [f32; 4], u: f32) -> f32 { if u <= 0.0 || u >= 1.0 { return u; } part(h[1], h[3], param(h, u)) }

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Key { pub t: T, pub v: f32, #[serde(default, skip_serializing_if = "is_soft")] pub ease: Ease }
fn is_soft(e: &Ease) -> bool { *e == Ease::Soft }

/// One number of a clip. Without keys it stays as it is; keys count time from the start of the clip.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Anim { pub v: f32, pub keys: Vec<Key> }
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Written { Plain(f32), Keys(Vec<Key>) }
impl Serialize for Anim { fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { if self.keys.is_empty() { Written::Plain(self.v) } else { Written::Keys(self.keys.clone()) }.serialize(s) } }
impl<'a> Deserialize<'a> for Anim {
    fn deserialize<D: serde::Deserializer<'a>>(d: D) -> Result<Self, D::Error> {
        Ok(match Written::deserialize(d)? { Written::Plain(v) => Anim::new(v), Written::Keys(mut keys) => { keys.sort_by_key(|k| k.t); Anim { v: keys.first().map_or(0.0, |k| k.v), keys } } })
    }
}
impl From<f32> for Anim { fn from(v: f32) -> Anim { Anim::new(v) } }
impl Anim {
    pub fn new(v: f32) -> Anim { Anim { v, keys: vec![] } }
    pub fn moves(&self) -> bool { !self.keys.is_empty() }
    pub fn at(&self, t: T) -> f32 {
        let k = &self.keys;
        if k.is_empty() { return self.v; }
        let i = k.partition_point(|k| k.t <= t);
        if i == 0 { return k[0].v; }
        if i == k.len() { return k[i - 1].v; }
        let (a, b) = (&k[i - 1], &k[i]);
        a.v + (b.v - a.v) * a.ease.at((t - a.t) as f32 / (b.t - a.t) as f32)
    }
    /// Changes the value at this time: with keys, by a key there; without, everywhere.
    pub fn set(&mut self, t: T, v: f32) { if self.keys.is_empty() { self.v = v } else { self.key(t, v); } }
    pub fn key(&mut self, t: T, v: f32) {
        match self.keys.binary_search_by_key(&t, |k| k.t) {
            Ok(i) => self.keys[i].v = v,
            Err(i) => { let ease = if i > 0 { self.keys[i - 1].ease } else { self.keys.first().map_or(Ease::Soft, |k| k.ease) }; let ease = if matches!(ease, Ease::Curve(_)) { Ease::Soft } else { ease }; self.keys.insert(i, Key { t, v, ease }); }
        }
    }
    /// A key within this distance.
    pub fn near(&self, t: T, by: T) -> Option<usize> { self.keys.iter().enumerate().filter(|(_, k)| (k.t - t).abs() <= by).min_by_key(|(_, k)| (k.t - t).abs()).map(|(i, _)| i) }
    pub fn remove(&mut self, i: usize) { if i < self.keys.len() { let k = self.keys.remove(i); if self.keys.is_empty() { self.v = k.v; } } }
    pub fn clear(&mut self, t: T) { self.v = self.at(t); self.keys.clear(); }
    pub fn shift(&mut self, by: T) { for k in &mut self.keys { k.t += by; } }
    /// Keeps the shape and changes the pace.
    pub fn stretch(&mut self, by: f64) { for k in &mut self.keys { k.t = (k.t as f64 * by).round() as T; } self.keys.dedup_by_key(|k| k.t); }
    /// Puts a key at `t` without changing the way the value goes.
    pub fn cut(&mut self, t: T) {
        let i = self.keys.partition_point(|k| k.t <= t);
        if i == 0 || i == self.keys.len() || self.keys[i - 1].t == t { return; }
        let (a, b) = (self.keys[i - 1], self.keys[i]);
        let u = (t - a.t) as f32 / (b.t - a.t) as f32;
        if let Some((l, r)) = a.ease.split(u) { self.keys[i - 1].ease = l; self.keys.insert(i, Key { t, v: a.v + (b.v - a.v) * a.ease.at(u), ease: r }); return; }
        // Bounces become many short straight ways.
        let v = |u: f32| a.v + (b.v - a.v) * a.ease.at(u);
        let mut at: Vec<T> = (1..40).map(|n| a.t + (b.t - a.t) * n / 40).chain([t]).collect();
        at.sort_unstable();
        at.dedup();
        self.keys[i - 1].ease = Ease::Line;
        for (n, x) in at.into_iter().filter(|x| *x > a.t && *x < b.t).enumerate() { self.keys.insert(i + n, Key { t: x, v: v((x - a.t) as f32 / (b.t - a.t) as f32), ease: Ease::Line }); }
    }
    /// The two halves around `t`, the second counting from there.
    pub fn split(&self, t: T) -> (Anim, Anim) {
        if self.keys.is_empty() { return (self.clone(), self.clone()); }
        let mut a = self.clone();
        a.cut(t);
        let v = a.at(t);
        let mut l = Anim { v, keys: a.keys.iter().copied().filter(|k| k.t <= t).collect() };
        let mut r = Anim { v, keys: a.keys.iter().copied().filter(|k| k.t >= t).map(|k| Key { t: k.t - t, ..k }).collect() };
        if let [k] = l.keys[..] { l = Anim::new(k.v); }
        if let [k] = r.keys[..] { r = Anim::new(k.v); }
        if l.keys.is_empty() && !a.keys.is_empty() { l = Anim::new(a.keys[0].v); }
        (l, r)
    }
    /// The area under the curve from 0 to `t`, in units of time.
    pub fn sum(&self, t: T) -> f64 {
        if self.keys.is_empty() { return self.v as f64 * t as f64; }
        let mut s = 0.0;
        let first = &self.keys[0];
        if t <= first.t { return first.v as f64 * t as f64; }
        // Before the start of the clip counts backwards.
        let mut from = 0;
        if first.t > 0 { s += first.v as f64 * first.t as f64; from = first.t; }
        for w in self.keys.windows(2) {
            let (a, b) = (w[0].t.max(from), w[1].t.min(t));
            if b <= a { continue; }
            const N: i64 = 16;
            let f = |i: i64| self.at_f(a as f64 + (b - a) as f64 * i as f64 / N as f64);
            let mut q = f(0) + f(N);
            // At the very end of a hold the value has already jumped.
            if w[0].ease == Ease::Hold { q = w[0].v as f64 * 2.0; }
            for i in 1..N { q += f(i) * if i % 2 == 1 { 4.0 } else { 2.0 }; }
            s += q * (b - a) as f64 / N as f64 / 3.0;
        }
        let last = self.keys.last().unwrap();
        if t > last.t { s += last.v as f64 * (t - last.t.max(from)) as f64; }
        s
    }
    fn at_f(&self, t: f64) -> f64 { let i = self.keys.partition_point(|k| k.t as f64 <= t); if i == 0 { return self.keys[0].v as f64; } if i == self.keys.len() { return self.keys[i - 1].v as f64; } let (a, b) = (&self.keys[i - 1], &self.keys[i]); a.v as f64 + (b.v - a.v) as f64 * a.ease.at(((t - a.t as f64) / (b.t - a.t) as f64) as f32) as f64 }
}
