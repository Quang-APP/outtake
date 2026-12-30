//! All sounds of a project at once.
use crate::{RATE, db, effects::{Lid, Work}, pace::Pace};
use outtake_core::{Clip, Id, Project, SAMPLE, SEC, T, What, samples};
use outtake_ff::Listener;
use std::{collections::HashMap, path::PathBuf, sync::Arc};

/// One clip that is being heard.
struct Voice { key: (Id, usize, String), ear: Option<Listener>, error: Option<String>, /// Where in the file the next pair comes from.
    pos: f64, pace: Pace, works: HashMap<Id, Work>, next: i64, ring: Vec<f32>, ring_at: i64, used: u64 }
impl Voice {
    fn read(ear: &mut Option<Listener>, at: i64, out: &mut [f32]) -> Result<(), String> {
        out.fill(0.0);
        let Some(e) = ear else { return Err("Audio decoder is unavailable".into()); };
        let skip = ((-at).max(0) as usize).min(out.len() / 2);
        if skip * 2 >= out.len() { return Ok(()); }
        let at = at.max(0);
        if e.pos() != at { e.seek(at).map_err(|e| e.0)?; }
        e.read(&mut out[skip * 2..]).map_err(|e| e.0)?; Ok(())
    }
    /// The same through a short memory, for reading in small overlapping steps or backwards.
    fn recall(&mut self, at: i64, out: &mut [f32], back: bool) {
        let n = out.len() as i64 / 2;
        let have = self.ring.len() as i64 / 2;
        if at < self.ring_at || at + n > self.ring_at + have {
            if back {
                let from = at + n - (RATE as i64).max(n);
                self.ring.resize((at + n - from) as usize * 2, 0.0);
                if let Err(e) = Self::read(&mut self.ear, from, &mut self.ring) { self.error.get_or_insert(e); }
                self.ring_at = from;
            } else {
                let keep = if at >= self.ring_at && at < self.ring_at + have { self.ring.drain(..(at - self.ring_at) as usize * 2); self.ring.len() } else { self.ring.clear(); 0 };
                self.ring_at = at;
                self.ring.resize(keep + (n as usize + 256) * 2 - keep.min(n as usize * 2), 0.0);
                if let Err(e) = Self::read(&mut self.ear, at + keep as i64 / 2, &mut self.ring[keep..]) { self.error.get_or_insert(e); }
            }
        }
        let k = (at - self.ring_at) as usize * 2;
        out.copy_from_slice(&self.ring[k..k + out.len()]);
    }
}
/// Mixes piece after piece. Asked for anything but the next piece it jumps there.
pub struct Mixer { pub project: Arc<Project>, voices: HashMap<Id, Voice>, turn: u64, lid: Lid, duck: HashMap<Id, f32>, /// The loudest of each track since it was last looked at.
    pub peaks: HashMap<Id, [f32; 2]>, pub all: [f32; 2], pub solo_clip: Option<Id>, offline:bool, error: Option<String> }
pub const STEP: usize = 480;
impl Mixer {
    pub fn new(project: Arc<Project>) -> Mixer { Mixer { project, voices: HashMap::new(), turn: 0, lid: Lid::default(), duck: HashMap::new(), peaks: HashMap::new(), all: [0.0; 2], solo_clip: None,offline:false, error: None } }
    /// Sequential export never revisits inactive voices; release decoder/effect buffers as soon as a clip leaves the mix.
    pub fn new_offline(project:Arc<Project>)->Mixer{let mut m=Self::new(project);m.offline=true;m}
    pub fn take_error(&mut self) -> Option<String> { self.error.take() }
    pub fn jumped(&mut self) { for v in self.voices.values_mut() { v.next = i64::MIN; } self.lid = Lid::default(); }
    /// 480 pairs, starting at this sample of the timeline.
    pub fn step(&mut self, at: i64, out: &mut [f32]) {
        debug_assert_eq!(out.len(), STEP * 2);
        self.turn += 1;
        out.fill(0.0);
        let p = self.project.clone();
        let (from, to) = (at * SAMPLE, (at + STEP as i64) * SAMPLE);
        let mut parts: Vec<(Id, Vec<f32>)> = vec![];
        let mut talk = 0f32;
        for tr in &p.sounds {
            if !p.plays(tr) { continue; }
            let mut sum: Option<Vec<f32>> = None;
            let i = tr.clips.partition_point(|c| c.end() <= from);
            for c in &tr.clips[i..] {
                if c.at >= to { break; }
                if !c.on || self.solo_clip.is_some_and(|s| s != c.id) { continue; }
                let s = sum.get_or_insert_with(|| vec![0.0; STEP * 2]);
                self.clip(&p, c, at, s);
            }
            let Some(mut s) = sum else { continue };
            let (g0, g1) = (tr.gain.at(from), tr.gain.at(to));
            if g0 != 1.0 || g1 != 1.0 { for (i, x) in s.chunks_exact_mut(2).enumerate() { let g = g0 + (g1 - g0) * i as f32 / STEP as f32; x[0] *= g; x[1] *= g; } }
            if tr.speech { talk = talk.max((s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()); }
            parts.push((tr.id, s));
        }
        for (id, mut s) in parts {
            let tr = p.track(id).unwrap();
            if tr.duck > 0.0 {
                // Down quickly when somebody speaks, up slowly after.
                let want = if talk > 0.012 { 1.0 - tr.duck } else { 1.0 };
                let g0 = *self.duck.get(&id).unwrap_or(&1.0);
                let g1 = g0 + (want - g0) * if want < g0 { 0.09 } else { 0.012 };
                for (i, x) in s.chunks_exact_mut(2).enumerate() { let g = g0 + (g1 - g0) * i as f32 / STEP as f32; x[0] *= g; x[1] *= g; }
                self.duck.insert(id, g1);
            }
            let k = self.peaks.entry(id).or_default();
            for x in s.chunks_exact(2) { k[0] = k[0].max(x[0].abs()); k[1] = k[1].max(x[1].abs()); }
            for (o, x) in out.iter_mut().zip(&s) { *o += x; }
        }
        self.lid.run(out);
        for x in out.chunks_exact(2) { self.all[0] = self.all[0].max(x[0].abs()); self.all[1] = self.all[1].max(x[1].abs()); }
        if self.offline{let t=self.turn;self.voices.retain(|_,v|v.used==t);}else if self.turn % 200 == 0 { let t = self.turn; self.voices.retain(|_, v| t - v.used < 300); }
    }
    fn clip(&mut self, p: &Project, c: &Clip, at: i64, sum: &mut [f32]) {
        let What::Sound { media, stream } = c.what else { return };
        let Some(m) = p.media(media) else { return };
        // The part of this piece in which the clip is there.
        let (c0, c1) = (samples(c.at), samples(c.end()));
        let (a, b) = ((c0 - at).max(0) as usize, ((c1 - at).max(0) as usize).min(STEP));
        if a >= b { return; }
        let n = b - a;
        let local = (at + a as i64) * SAMPLE - c.at;
        let turn = self.turn;
        let v = self.voices.entry(c.id).or_insert_with(|| Voice { key: (0, 0, String::new()), ear: None, error: None, pos: 0.0, pace: Pace::new(), works: HashMap::new(), next: i64::MIN, ring: vec![], ring_at: 0, used: turn });
        v.used = turn;
        if v.key.0 != media || v.key.1 != stream || v.key.2 != m.path { v.key = (media, stream, m.path.clone()); v.error = None; v.ear = match Listener::open(&PathBuf::from(&m.path), stream) { Ok(e) => Some(if self.offline { e.strict() } else { e }), Err(e) => { v.error = Some(e.0); None } }; v.next = i64::MIN; }
        let here = at + a as i64;
        let delay: usize = c.tone.fx.iter().filter(|f| f.on).map(|f| Work::delay(&f.kind)).sum();
        let fresh = v.next != here;
        if fresh {
            v.pos = c.source(local) as f64 / SAMPLE as f64;
            v.pace.clear();
            v.works.clear();
            v.ring.clear();
            // Effects that answer late are asked early.
            if delay > 0 { let mut b = vec![0.0; delay * 2]; Self::pull(v, c, local, &mut b); Self::shape(v, c, local, &mut b); }
        }
        v.next = here + n as i64;
        let mut buf = vec![0.0; n * 2];
        // Rounding must not add up over an hour.
        let want = c.source(local) as f64 / SAMPLE as f64 + if c.back { -(delay as f64) } else { delay as f64 };
        if !fresh && (v.pos - want).abs() > 960.0 && !(c.pitch && c.speed.moves()) { v.pos = want; }
        Self::pull(v, c, local, &mut buf);
        Self::shape(v, c, local, &mut buf);
        if self.offline { if let Some(e) = v.error.take() { self.error.get_or_insert_with(|| format!("Cannot decode {} stream {stream}: {e}", m.path)); } }
        let g = |t: T| {
            let mut g = db(c.tone.gain.at(t));
            // No clip starts or ends with a crack.
            let (rise, fall) = (c.tone.rise.max(SEC / 400), c.tone.fall.max(SEC / 400));
            if t < rise { let u = t as f32 / rise as f32; g *= (u * std::f32::consts::FRAC_PI_2).sin(); }
            if c.long - t < fall { let u = (c.long - t).max(0) as f32 / fall as f32; g *= (u * std::f32::consts::FRAC_PI_2).sin(); }
            g
        };
        let pan = c.tone.pan.at(local).clamp(-1.0, 1.0);
        let (l, r) = ((1.0 - pan.max(0.0)), (1.0 + pan.min(0.0)));
        const K: usize = 48;
        for (j, piece) in buf.chunks_mut(K * 2).enumerate() {
            let t0 = local + (j * K) as i64 * SAMPLE;
            let k = piece.len() / 2;
            let (g0, g1) = (g(t0), g(t0 + k as i64 * SAMPLE));
            for (i, x) in piece.chunks_exact(2).enumerate() { let g = g0 + (g1 - g0) * i as f32 / k as f32; let o = (a + j * K + i) * 2; sum[o] += x[0] * g * l; sum[o + 1] += x[1] * g * r; }
        }
    }
    /// The sound itself at the pace of the clip.
    fn pull(v: &mut Voice, c: &Clip, local: T, out: &mut [f32]) {
        let rate = c.speed.at(local);
        let n = out.len() / 2;
        if !c.back && !c.speed.moves() && rate == 1.0 { if let Err(e) = Voice::read(&mut v.ear, v.pos.round() as i64, out) { v.error.get_or_insert(e); } v.pos += n as f64; return; }
        if rate < 0.02 { return; }
        if c.back {
            // Read forwards, played from the end.
            let need = (n as f64 * rate as f64).ceil() as usize + 2;
            let to = v.pos.floor() as i64;
            let mut b = vec![0.0; need * 2];
            v.recall(to - need as i64 + 1, &mut b, true);
            for i in 0..n { let s = i as f64 * rate as f64; let j = need - 1 - (s as usize).min(need - 1); out[i * 2] = b[j * 2]; out[i * 2 + 1] = b[j * 2 + 1]; }
            v.pos -= n as f64 * rate as f64;
            return;
        }
        if c.pitch && (0.24..=6.0).contains(&rate) {
            if v.ring.is_empty() { v.ring_at = v.pos.round() as i64; v.ring.push(0.0); }
            let (ear, at, error) = (&mut v.ear, &mut v.ring_at, &mut v.error);
            v.pace.run(rate, out, &mut |b| { if let Err(e) = Voice::read(ear, *at, b) { error.get_or_insert(e); } *at += b.len() as i64 / 2; });
            v.pos += n as f64 * rate as f64;
            return;
        }
        let first = v.pos.floor() as i64;
        let need = ((v.pos - first as f64) + n as f64 * rate as f64).ceil() as usize + 3;
        let mut b = vec![0.0; need * 2];
        v.recall(first - 1, &mut b, false);
        // Much faster: the average of what is passed, so that it doesn't hiss.
        let wide = (rate as usize).clamp(1, 32);
        for i in 0..n {
            let s = v.pos - first as f64 + i as f64 * rate as f64 + 1.0;
            let j = s as usize;
            let u = (s - j as f64) as f32;
            for k in 0..2 { let mut o = 0.0; for w in 0..wide { let j = (j + w).min(need - 2); o += b[j * 2 + k] * (1.0 - u) + b[(j + 1) * 2 + k] * u; } out[i * 2 + k] = o / wide as f32; }
        }
        v.pos += n as f64 * rate as f64;
    }
    fn shape(v: &mut Voice, c: &Clip, local: T, x: &mut [f32]) { for f in &c.tone.fx { if f.on { v.works.entry(f.id).or_default().run(f, local, x); } } }
    /// A whole stretch at once, for writing a film.
    pub fn stretch(&mut self, from: i64, out: &mut Vec<f32>, n: usize) { let mut b = [0f32; STEP * 2]; let mut at = from; let end = from + n as i64; while at < end { self.step(at, &mut b); let k = ((end - at) as usize).min(STEP); out.extend_from_slice(&b[..k * 2]); at += STEP as i64; } let _ = RATE; }
}
