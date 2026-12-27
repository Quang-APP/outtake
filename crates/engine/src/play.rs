//! Runs a project in real time. What is heard leads, the pictures follow: sound that stops for an instant is noticed,
//! a picture that is shown a moment longer is not.
use outtake_core::{Id, Project, SAMPLE, SEC, T, samples};
use outtake_sound::{RATE, device::{self, Running}, mix::{Mixer, STEP}};
use std::{collections::{HashMap, VecDeque}, sync::{Arc, Condvar, Mutex}, time::{Duration, Instant}};

#[derive(Default, Clone)]
pub struct Meters { pub tracks: HashMap<Id, [f32; 2]>, pub all: [f32; 2] }
struct Job { project: Arc<Project>, /// The next sample to mix, while it runs.
    at: Option<i64>, /// A short piece to be heard once, while the playhead is pulled.
    taste: Option<i64>, turn: u64, quit: bool, solo: Option<Id> }
#[derive(Default)]
struct Ring { q: VecDeque<f32>, /// The sample on the timeline that is first in it.
    first: i64, /// When that sample is heard, as of the last time the loudspeaker asked.
    clock: Option<(Instant, i64)>, turn: u64, runs: bool, volume: f32 }
struct Post { job: Mutex<Job>, bell: Condvar, ring: Mutex<Ring>, meters: Mutex<Meters>, gone: Mutex<bool> }
/// How long a sample is on its way through the loudspeaker's own store.
const WAY: Duration = Duration::from_millis(32);
const AHEAD: usize = RATE * 12 / 100;

pub struct Player { post: Arc<Post>, dev: Option<Running>, dev_failed: Option<Instant>, pub out: String, start: Option<(Instant, T)>, rate: f64, pub round: Option<(T, T)>, idle: Instant, thread: Option<std::thread::JoinHandle<()>>, pub volume: f32, pub mute: bool, still: T }
impl Player {
    pub fn new(project: Arc<Project>) -> Player {
        let post = Arc::new(Post { job: Mutex::new(Job { project, at: None, taste: None, turn: 0, quit: false, solo: None }), bell: Condvar::new(), ring: Mutex::default(), meters: Mutex::default(), gone: Mutex::new(false) });
        let p = post.clone();
        let thread = std::thread::Builder::new().name("mixer".into()).spawn(move || mix(&p)).ok();
        Player { post, dev: None, dev_failed: None, out: String::new(), start: None, rate: 1.0, round: None, idle: Instant::now(), thread, volume: 1.0, mute: false, still: 0 }
    }
    /// Heard from the next moment on, also while it runs.
    pub fn set(&mut self, p: &Arc<Project>) { let mut j = self.post.job.lock().unwrap(); if !Arc::ptr_eq(&j.project, p) { j.project = p.clone(); drop(j); self.post.bell.notify_all(); } }
    pub fn solo(&mut self, c: Option<Id>) { self.post.job.lock().unwrap().solo = c; }
    fn speaker(&mut self) {
        if std::mem::take(&mut *self.post.gone.lock().unwrap()) { self.dev = None; }
        if self.dev.is_some() || self.dev_failed.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) { return; }
        let (p, q) = (self.post.clone(), self.post.clone());
        let r = device::play(&self.out, Box::new(move |b| p.fill(b)), Box::new(move |_| *q.gone.lock().unwrap() = true));
        match r { Ok(r) => self.dev = Some(r), Err(_) => self.dev_failed = Some(Instant::now()) }
    }
    pub fn output(&mut self, id: &str) { if self.out != id { self.out = id.into(); self.dev = None; self.dev_failed = None; } }
    pub fn play(&mut self, t: T, rate: f64) {
        (self.rate, self.start) = (rate, Some((Instant::now(), t)));
        self.speaker();
        let sound = rate == 1.0;
        let turn = { let mut j = self.post.job.lock().unwrap(); j.turn += 1; j.taste = None; j.at = sound.then(|| samples(t)); j.turn };
        { let mut r = self.post.ring.lock().unwrap(); r.q.clear(); r.first = samples(t); r.turn = turn; r.clock = None; r.runs = sound; r.volume = if self.mute { 0.0 } else { self.volume }; }
        self.post.bell.notify_all();
    }
    pub fn stop(&mut self) {
        self.still = self.pos();
        self.start = None;
        let turn = { let mut j = self.post.job.lock().unwrap(); j.turn += 1; j.at = None; j.turn };
        { let mut r = self.post.ring.lock().unwrap(); r.runs = false; r.q.clear(); r.turn = turn; r.clock = None; }
        self.idle = Instant::now();
        *self.post.meters.lock().unwrap() = Meters::default();
    }
    pub fn playing(&self) -> bool { self.start.is_some() }
    pub fn rate(&self) -> f64 { if self.start.is_some() { self.rate } else { 0.0 } }
    pub fn loud(&mut self, v: f32, mute: bool) { (self.volume, self.mute) = (v, mute); self.post.ring.lock().unwrap().volume = if mute { 0.0 } else { v }; }
    /// Where it is now.
    pub fn pos(&mut self) -> T {
        let Some((from, t)) = self.start else { return self.still };
        let now = Instant::now();
        let mut at = t + (now.duration_since(from).as_secs_f64() * self.rate * SEC as f64) as T;
        if self.rate == 1.0 && self.dev.is_some() {
            let heard = self.post.ring.lock().unwrap().clock;
            match heard {
                Some((when, s)) => {
                    let d = if now >= when { now.duration_since(when).as_secs_f64() } else { -when.duration_since(now).as_secs_f64() };
                    let ear = s * SAMPLE + (d * SEC as f64) as T;
                    let off = ear - at;
                    // Small differences are walked off, so that the pictures run evenly.
                    let fix = if off.abs() > SEC / 12 { off } else { off / 24 };
                    self.start = Some((from, t + fix));
                    at += fix;
                }
                // Until the first sample is heard the picture waits, but not for ever.
                None if now.duration_since(from) < Duration::from_millis(600) => { self.start = Some((now, t)); at = t; }
                None => {}
            }
        }
        at.max(0)
    }
    /// A short piece of the sound under the playhead.
    pub fn taste(&mut self, t: T) { if self.start.is_some() || self.mute { return; } self.speaker(); self.idle = Instant::now(); self.post.ring.lock().unwrap().volume = self.volume; let mut j = self.post.job.lock().unwrap(); j.taste = Some(samples(t)); drop(j); self.post.bell.notify_all(); }
    /// Lets go of the loudspeaker after a while without use. Call now and then.
    pub fn rest(&mut self) { if self.start.is_none() && self.dev.is_some() && self.idle.elapsed() > Duration::from_secs(8) { self.dev = None; } if self.start.is_some() && self.rate == 1.0 { self.speaker(); } }
    pub fn meters(&self) -> Meters { let mut m = self.post.meters.lock().unwrap(); let c = m.clone(); let fall = |v: &mut [f32; 2]| { v[0] *= 0.86; v[1] *= 0.86; }; m.tracks.values_mut().for_each(fall); fall(&mut m.all); c }
}
impl Drop for Player { fn drop(&mut self) { self.dev = None; self.post.job.lock().unwrap().quit = true; self.post.bell.notify_all(); if let Some(t) = self.thread.take() { let _ = t.join(); } } }
impl Post {
    fn fill(&self, b: &mut [f32]) {
        let mut r = self.ring.lock().unwrap();
        let n = r.q.len().min(b.len());
        for (o, x) in b.iter_mut().zip(r.q.drain(..n)) { *o = x; }
        b[n..].fill(0.0);
        if r.volume != 1.0 { let v = r.volume; for x in b.iter_mut() { *x *= v; } }
        if r.runs && n > 0 { r.clock = Some((Instant::now() + WAY, r.first)); r.first += n as i64 / 2; }
        drop(r);
        self.bell.notify_all();
    }
}
fn mix(p: &Post) {
    let mut m: Option<Mixer> = None;
    let mut turn = 0;
    let mut b = [0f32; STEP * 2];
    loop {
        let (at, project, now, taste) = {
            let mut j = p.job.lock().unwrap();
            loop {
                if j.quit { return; }
                if let Some(t) = j.taste.take() { break (None, j.project.clone(), j.turn, Some(t)); }
                if let Some(a) = j.at { let full = { let r = p.ring.lock().unwrap(); r.turn == j.turn && r.q.len() / 2 >= AHEAD }; if !full { if let Some(m) = &mut m { m.solo_clip = j.solo; } break (Some(a), j.project.clone(), j.turn, None); } }
                let idle = j.at.is_none();
                let (n, w) = p.bell.wait_timeout(j, Duration::from_millis(if idle { 4000 } else { 100 })).unwrap();
                j = n;
                // Nobody listens any more: the files are closed.
                if idle && w.timed_out() && j.at.is_none() && j.taste.is_none() { m = None; }
            }
        };
        let m = m.get_or_insert_with(|| Mixer::new(project.clone()));
        m.project = project;
        if let Some(t) = taste {
            m.jumped();
            let mut v = vec![];
            m.stretch(t, &mut v, RATE * 7 / 100);
            let n = v.len() / 2;
            for (i, x) in v.chunks_exact_mut(2).enumerate() { let g = (i.min(n - i) as f32 / 480.0).min(1.0); x[0] *= g; x[1] *= g; }
            let mut r = p.ring.lock().unwrap();
            if !r.runs { r.q.clear(); r.q.extend(v); }
            m.jumped();
            continue;
        }
        let Some(at) = at else { continue };
        if now != turn { turn = now; m.jumped(); }
        m.step(at, &mut b);
        let mut j = p.job.lock().unwrap();
        if j.turn != now { continue; }
        j.at = Some(at + STEP as i64);
        let mut r = p.ring.lock().unwrap();
        r.q.extend(b);
        drop(r);
        drop(j);
        let mut k = p.meters.lock().unwrap();
        for (id, v) in m.peaks.drain() { let e = k.tracks.entry(id).or_default(); *e = [e[0].max(v[0]), e[1].max(v[1])]; }
        let a = std::mem::take(&mut m.all);
        k.all = [k.all[0].max(a[0]), k.all[1].max(a[1])];
    }
}
