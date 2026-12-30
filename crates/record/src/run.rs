//! The recorder at work: takes a picture and a stretch of sound at every beat of a steady clock, and hands them to the writer.
use crate::*;
use outtake_core::Note;
use outtake_ff::{Box_, Codec, Film, Packet, Rate, Shape, SoundOut, VideoOut, Voice};
use outtake_sound::device::{self, Slide, Whose};
use std::{collections::VecDeque, io::Write, path::{Path, PathBuf}, sync::{Arc, Condvar, Mutex, mpsc}, time::{Duration, Instant}};

/// What the window shows.
#[derive(Clone, Default)]
pub struct State {
    pub ready: bool, pub error: Option<String>, /// A file is being written, and since when, without pauses.
    pub on: bool, pub paused: bool, pub finalizing: bool, pub replay_saving: bool, pub secs: f64, pub bytes: u64, pub room: Option<u64>, pub size: (usize, usize),
    pub maker: String, pub way: String, /// Pictures that had to be left out because the computer couldn't keep up.
    pub missed: u64, /// Pictures the screen really gave in the last second.
    pub fresh: u32, /// Name and loudness, 0 to 1.
    pub levels: Vec<(String, f32)>, /// How much of the last moments is kept, in seconds, and the memory for it.
    pub kept: f64, pub kept_bytes: u64, pub done: Vec<Done>, pub marks: u32, /// Something to say that isn't the end.
    pub word: Option<&'static str>, pub token: Option<String>, /// What the camera sees.
    pub cam: Option<cam::Seen>,
}
/// A finished file.
#[derive(Clone, Debug)]
pub struct Done { pub path: PathBuf, /// The last moments, saved after the fact.
    pub moment: bool, /// The outline of each sound, so that nobody has to read the file again for it.
    pub waves: Vec<Vec<u8>> }
pub enum Do { Begin, End, Again, Mark, Pause, Note(Note, Instant), Quit }
struct Ear { name: &'static str, slide: Mutex<Slide>, /// How long its sound takes to get here.
    behind: f64 }
struct Hall { latest: Mutex<(Option<Arc<Shot>>, u64)>, ready: Mutex<Option<Ready>>, cv: Condvar, state: Mutex<State>, wake: Box<dyn Fn() + Send + Sync>, crop: Option<[u32; 4]> }
impl Hall { fn say(&self, f: impl FnOnce(&mut State)) { f(&mut self.state.lock().unwrap()); (self.wake)(); } }
impl Sink for Hall {
    fn ready(&self, r: Ready) { *self.ready.lock().unwrap() = Some(r); self.cv.notify_all(); }
    fn shot(&self, s: Shot) { let mut l = self.latest.lock().unwrap(); l.0 = Some(Arc::new(s)); l.1 += 1; }
    fn gone(&self, why: String) { let _ = self.crop; self.say(|s| s.error = Some(why)); self.cv.notify_all(); }
    fn token(&self, t: String) { self.say(|s| s.token = Some(t)); }
}
/// A running recorder. Pictures come in from the start; a file is only written after `begin`.
pub struct Recorder { tx: mpsc::Sender<Do>, hall: Arc<Hall>, join: Option<std::thread::JoinHandle<()>> }
impl Recorder {
    pub fn open(o: Order, wake: impl Fn() + Send + Sync + 'static) -> Recorder {
        let (tx, rx) = mpsc::channel();
        let hall = Arc::new(Hall { latest: Default::default(), ready: Default::default(), cv: Default::default(), state: Default::default(), wake: Box::new(wake), crop: o.crop });
        let h = hall.clone();
        let tx2 = tx.clone();
        let join = std::thread::Builder::new().name("recorder".into()).spawn(move || if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&o, &h, rx, tx2))).unwrap_or_else(|_| Err("Something broke inside the recorder".into())) { outtake_core::diary::line(&format!("the recorder ended: {e}")); h.say(|s| { s.error.get_or_insert(e); s.on = false; }) }).ok();
        Recorder { tx, hall, join }
    }
    pub fn tell(&self, d: Do) { let _ = self.tx.send(d); }
    pub fn state(&self) -> State { self.hall.state.lock().unwrap().clone() }
    /// Takes the finished files out of the state, so that each is told only once.
    pub fn take_done(&self) -> Vec<Done> { std::mem::take(&mut self.hall.state.lock().unwrap().done) }
    /// Ends everything and hands over what was still being written.
    pub fn close(mut self) -> Vec<Done> { self.tell(Do::Quit); if let Some(j) = self.join.take() { let _ = j.join(); } self.take_done() }
    pub fn take_token(&self) -> Option<String> { self.hall.state.lock().unwrap().token.take() }
    pub fn take_word(&self) -> Option<&'static str> { self.hall.state.lock().unwrap().word.take() }
    /// The newest picture, for a look at what is recorded. Only when it lies in memory.
    pub fn look(&self) -> Option<Arc<Shot>> { self.hall.latest.lock().unwrap().0.clone() }
}
impl Drop for Recorder { fn drop(&mut self) { self.tell(Do::Quit); if let Some(j) = self.join.take() { let _ = j.join(); } } }

/// Which writer works here for this kind of video; tried out once.
pub fn best(codec: Codec) -> Result<(outtake_ff::Maker, Vec<String>), String> {
    static ALL: Mutex<Vec<(Codec, Result<(outtake_ff::Maker, Vec<String>), String>)>> = Mutex::new(vec![]);
    let mut all = ALL.lock().unwrap();
    if let Some(x) = all.iter().find(|x| x.0 == codec) { return x.1.clone(); }
    let r = VideoOut::best(codec, Shape { w: 1920, h: 1080, fps: (60, 1), rate: Rate::Look(23), gop: 60, live: true }).map(|(v, no)| (v.maker, no.into_iter().map(|(m, e)| format!("{}: {e}", m.name)).collect())).map_err(|e| e.0);
    all.push((codec, r.clone()));
    r
}

const RATE: i64 = 48_000;
enum Msg { Picture(Packet), Sound(usize, Packet), /// A new file begins at this beat. One stretch of memory instead, when `again`.
    Open { film: Film, path: PathBuf, at: i64, again: bool, size: (usize, usize) },
    Hold(i64), Go(i64), Close(i64), Note(Note), Reset, Quit }

fn work(o: &Order, hall: &Arc<Hall>, rx: mpsc::Receiver<Do>, tx: mpsc::Sender<Do>) -> Result<(), String> {
    std::fs::create_dir_all(&o.folder).map_err(|e| format!("{}: {e}", o.folder.display()))?;
    let (maker, no) = best(o.codec)?;
    for n in no { log(&n); }
    // Listening starts first: it takes longest to settle.
    let mut ears: Vec<Arc<Ear>> = vec![];
    let mut keep: Vec<device::Running> = vec![];
    let mut add = |name: &'static str, behind: f64, on: &dyn Fn(device::Hear, device::Gone) -> Result<device::Running, String>, mono: bool| {
        let e = Arc::new(Ear { name, slide: Mutex::new(Slide::new(1920)), behind });
        let (e1, h) = (e.clone(), hall.clone());
        match on(Box::new(move |b| { let mut s = e1.slide.lock().unwrap(); if mono { s.push_mono(b) } else { s.push(b) } }), Box::new(move |_| h.say(|s| s.word = Some("The microphone is gone")))) {
            Ok(r) => { keep.push(r); ears.push(e); }
            Err(x) => { log(&format!("{name}: {x}")); hall.say(|s| s.word = Some(if mono { "The microphone can't be opened" } else { "The computer's sound can't be recorded" })); }
        }
    };
    if o.game { add("Game", GAME, &|f, _| device::overhear(if o.talk { Whose::Rest } else { Whose::All }, f), false); }
    if o.talk { add("Voices", GAME, &|f, _| device::overhear(Whose::Talk, f), false); }
    if let Some(m) = &o.mic { add("Mic", MIC, &|f, g| device::record(m, f, g), true); }
    hall.say(|s| s.levels = ears.iter().map(|e| (e.name.to_string(), 0.0)).collect());

    let cam = o.cam.as_ref().and_then(|c| match cam::Cam::open(c) { Ok(c) => Some(c), Err(e) => { log(&format!("camera: {e}")); hall.say(|s| s.word = Some("The camera can't be opened")); None } });
    hall.say(|s| s.cam = cam.as_ref().map(|c| c.seen.clone()));
    let mut cam_file = PathBuf::new();
    let plan = |card| Plan { fps: o.fps, high: o.high, crop: o.crop, pointer: o.pointer, card };
    let sink: Arc<dyn Sink> = hall.clone();
    let mut _source = start(&o.source, plan(maker.card), sink.clone())?;
    // The desktop may be asking the person now, so this can take as long as it takes.
    let wait = |hall: &Hall| -> Result<Option<Ready>, String> {
        let mut r = hall.ready.lock().unwrap();
        loop {
            if let Some(x) = r.take() { return Ok(Some(x)); }
            if let Some(e) = hall.state.lock().unwrap().error.clone() { return Err(e); }
            while let Ok(d) = rx.try_recv() { if matches!(d, Do::Quit) { return Ok(None); } }
            r = hall.cv.wait_timeout(r, Duration::from_millis(100)).unwrap().0;
        }
    };
    let Some(mut ready) = wait(hall)? else { return Ok(()) };
    let shape = |r: &Ready| Shape { w: r.w, h: r.h, fps: (o.fps, 1), rate: Rate::Look(o.look), gop: o.fps, live: true };
    let mut enc = match VideoOut::open(maker, o.codec, shape(&ready), ready.pool.as_deref()) {
        Ok(e) => e,
        Err(e) if ready.pool.is_some() => {
            // The short way over the card failed: the long one through memory is left.
            log(&format!("{}: {}", ready.way, e.0));
            _source = start(&o.source, plan(None), sink.clone())?;
            hall.latest.lock().unwrap().0 = None;
            match wait(hall)? { Some(r) => ready = r, None => return Ok(()) }
            VideoOut::open(maker, o.codec, shape(&ready), None).map_err(|e| e.0)?
        }
        Err(e) => return Err(e.0),
    };
    log(&format!("{}x{} at {}, {} ({}), {}", ready.w, ready.h, o.fps, maker.name, maker.label, ready.way));
    let (wtx, wrx) = mpsc::sync_channel::<Msg>(2048);
    let (h2, fps, names, folder, again) = (hall.clone(), o.fps as i64, ears.len(), o.folder.clone(), o.again as f64);
    let writer = std::thread::Builder::new().name("writer".into()).spawn(move || { let h = h2.clone(); if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write(h2, wrx, fps, names, again, folder))).is_err() { h.say(|s| { s.error = Some("Something broke inside the recorder".into()); s.on = false; }); } }).map_err(|e| e.to_string())?;
    let _watch = input(o, tx);
    hall.say(|s| { s.ready = true; s.size = (ready.w, ready.h); s.maker = maker.label.into(); s.way = ready.way.clone(); });

    let fps = o.fps as i64;
    let per = 1.0 / o.fps as f64;
    let t0 = Instant::now();
    let when = |n: i64| t0 + Duration::from_secs_f64(n as f64 * per);
    let mut n = 0i64;
    // The present stretch: at which beat it began, the sound writers, how much sound each has given.
    struct Run { from: i64, outs: Vec<SoundOut>, got: Vec<i64> }
    let mut run: Option<Run> = None;
    let (mut on, mut paused, mut whole, mut until) = (false, false, false, None::<i64>);
    let mut held = vec![];
    let mut levels = vec![0f32; ears.len()];
    let (mut seen, mut last_seen, mut told) = (0u64, 0u64, Instant::now());
    let mut place = (0f32, 0f32);
    let mut b = vec![];
    let mut quit = false;
    let mut pending_begin = false;
    let r = (|| -> Result<(), String> {
        loop {
            // What the person wants, as soon as they want it.
            loop {
                let left = when(n).saturating_duration_since(Instant::now());
                let d = if left.is_zero() { rx.try_recv().ok() } else { rx.recv_timeout(left).ok() };
                let Some(d) = d else { if when(n) <= Instant::now() { break } else { continue } };
                held.push(d);
                if matches!(held.last(), Some(Do::Quit)) { break; }
            }
            let late = ((t0.elapsed().as_secs_f64() - n as f64 * per) / per) as i64;
            if late > 2 && run.is_some() { n += late; hall.state.lock().unwrap().missed += late as u64; } else if late > 2 { n += late; }
            let active = on || until.is_some() || o.again > 0;
            let (shot, count) = { let l = hall.latest.lock().unwrap(); (l.0.clone(), l.1) };
            let shot = match shot { Some(s) => s, None if t0.elapsed().as_secs() > 6 && !quit => return Err("The screen gives no picture".into()), None => { if held.iter().any(|d| matches!(d, Do::Quit)) { return Ok(()); } std::thread::sleep(Duration::from_millis(5)); n += 1; continue; } };
            if count != seen { seen = count; }
            // The writer may finish early when disk space runs out. Keep the
            // command-side state in sync before accepting another take.
            { let s = hall.state.lock().unwrap(); if on && !s.on { on = false; paused = false; until = Some(n + fps); if let Some(c) = &cam { c.end(); } }
              if pending_begin && !s.finalizing && !on && !quit { pending_begin = false; held.push(Do::Begin); } }
            if !on && until.is_none() && o.again == 0 && !hall.state.lock().unwrap().finalizing { run = None; }
            for d in std::mem::take(&mut held) {
                let beat = run.as_ref().map_or(0, |r| n - r.from);
                match d {
                    Do::Begin if !on && !quit => {
                        if hall.state.lock().unwrap().finalizing { pending_begin = true; continue; }
                        until = None;
                        if run.is_none() { begin(&mut run, n, &ears, |from, outs, got| Run { from, outs, got })?; let _ = wtx.send(Msg::Reset); }
                        let r = run.as_ref().unwrap();
                        let path = disk::fresh(&o.folder, "Take");
                        let film = film(&path, &enc, &r.outs, &ears)?;
                        cam_file = path.with_extension("cam.mkv");
                        if let Some(c) = &cam { c.film(cam_file.clone(), when(n)); }
                        let _ = wtx.send(Msg::Open { film, path, at: n - r.from, again: false, size: (ready.w, ready.h) });
                        (on, paused, whole) = (true, false, true);
                        hall.say(|s| { s.on = true; s.paused = false; s.finalizing = false; s.marks = 0; s.missed = 0; s.secs = 0.0; });
                    }
                    Do::End if on => { on = false; until = Some(n + fps); if let Some(c) = &cam { c.end(); } hall.say(|s| { s.on = false; s.paused = false; s.finalizing = true; }); let _ = wtx.send(Msg::Close(beat)); }
                    Do::Pause if on => { paused = !paused; let _ = wtx.send(if paused { Msg::Hold(beat) } else { whole = true; Msg::Go(beat) }); if let Some(c) = &cam { if paused { c.hold() } else { c.film(cam_file.clone(), Instant::now()) } } hall.say(|s| s.paused = paused); }
                    Do::Again if o.again > 0 && run.is_some() => { if hall.state.lock().unwrap().replay_saving { hall.say(|s| s.word = Some("Still saving the previous moment")); continue; } hall.say(|s|s.replay_saving=true); let path = disk::fresh(&o.folder, "Moment"); let film = film(&path, &enc, &run.as_ref().unwrap().outs, &ears)?; let _ = wtx.send(Msg::Open { film, path, at: beat, again: true, size: (ready.w, ready.h) }); until = Some(n + fps).filter(|_| !on).or(until); }
                    Do::Mark if run.is_some() => { let _ = wtx.send(Msg::Note(Note::Mark(beat * 1_000_000 / fps))); if on { hall.say(|s| s.marks += 1); } }
                    Do::Note(x, t) => if let Some(r) = &run {
                        let us = t.saturating_duration_since(when(r.from)).as_micros() as i64;
                        let at = shot.pointer.unwrap_or(place);
                        let _ = wtx.send(Msg::Note(match x { Note::Click(_, k, ..) => Note::Click(us, k, at.0, at.1), Note::Key(_, k) => Note::Key(us, k), Note::Move(_, x, y) => { place = (x, y); Note::Move(us, x, y) } x => x }));
                    },
                    Do::Quit => { pending_begin = false; if on { hall.say(|s| {s.on=false;s.paused=false;s.finalizing=true;}); let _ = wtx.send(Msg::Close(beat)); on = false; until = Some(n + fps / 2); } quit = true; }
                    _ => {}
                }
            }
            if quit && until.is_none() { return Ok(()); }
            if until.is_some_and(|u| n >= u) { until = None; if quit { return Ok(()); } if o.again == 0 && !on && !hall.state.lock().unwrap().finalizing { run = None; } }
            if active && run.is_none() && (on || o.again > 0) { begin(&mut run, n, &ears, |from, outs, got| Run { from, outs, got })?; whole = true; let _ = wtx.send(Msg::Reset); }
            if let Some(r) = &mut run {
                let mut f = shot.raw.again();
                f.set_pts(n);
                for p in enc.send(&f, std::mem::take(&mut whole)).map_err(|e| e.0)? { let p = p.earlier(r.from); if p.pts() >= 0 && wtx.send(Msg::Picture(p)).is_err() { return Err("The file could not be written".into()); } }
                let goal = (n - r.from + 1) * RATE / fps;
                for (i, e) in ears.iter().enumerate() {
                    let long = (goal - r.got[i]).clamp(0, RATE) as usize;
                    b.resize(long * 2, 0f32);
                    e.slide.lock().unwrap().pull(&mut b);
                    levels[i] = b.iter().fold(levels[i] * 0.9, |a, s| a.max(s.abs()));
                    // What comes first was played before the first picture.
                    let skip = (-r.got[i]).clamp(0, long as i64) as usize;
                    r.got[i] += long as i64;
                    for p in r.outs[i].push(&b[skip * 2..]).map_err(|e| e.0)? { let _ = wtx.send(Msg::Sound(i, p)); }
                }
                if let Some((x, y)) = shot.pointer && ((x - place.0).abs() > 0.0004 || (y - place.1).abs() > 0.0004) { place = (x, y); let _ = wtx.send(Msg::Note(Note::Move((n - r.from) * 1_000_000 / fps, x, y))); }
            } else {
                let long = (RATE / fps) as usize;
                b.resize(long * 2, 0f32);
                for (i, e) in ears.iter().enumerate() { e.slide.lock().unwrap().pull(&mut b); levels[i] = b.iter().fold(levels[i] * 0.9, |a, s| a.max(s.abs())); }
            }
            if n % (fps / 15).max(1) == 0 {
                let mut s = hall.state.lock().unwrap();
                for (l, v) in s.levels.iter_mut().zip(&levels) { l.1 = *v; }
                if told.elapsed().as_secs_f64() >= 1.0 { s.fresh = ((seen - last_seen) as f64 / told.elapsed().as_secs_f64()).round() as u32; last_seen = seen; told = Instant::now(); }
                if s.error.is_some() && !quit { quit = true; held.push(Do::Quit); }
                drop(s);
                (hall.wake)();
            }
            n += 1;
        }
    })();
    let _ = wtx.send(Msg::Quit);
    let _ = writer.join();
    drop(keep);
    r
}
/// How far sound trails behind the picture on its way here, in seconds.
const GAME: f64 = if cfg!(windows) { 0.062 } else { 0.110 };
const MIC: f64 = 0.056;

fn begin<R>(run: &mut Option<R>, n: i64, ears: &[Arc<Ear>], make: impl FnOnce(i64, Vec<SoundOut>, Vec<i64>) -> R) -> Result<(), String> {
    let outs = ears.iter().map(|_| SoundOut::open(Voice::Pcm)).collect::<Result<Vec<_>, _>>().map_err(|e| e.0)?;
    *run = Some(make(n, outs, ears.iter().map(|e| -((e.behind * RATE as f64) as i64)).collect()));
    Ok(())
}
fn film(path: &Path, enc: &VideoOut, outs: &[SoundOut], ears: &[Arc<Ear>]) -> Result<Film, String> {
    let e = |e: outtake_ff::Error| e.0;
    let mut f = Film::create(path, Box_::Mkv).map_err(e)?;
    f.picture(enc).map_err(e)?;
    for (o, x) in outs.iter().zip(ears) { f.sound(o, x.name).map_err(e)?; }
    f.note("ENCODER_APP", "Outtake");
    f.begin().map_err(e)?;
    Ok(f)
}
pub(crate) fn log(s: &str) { outtake_core::diary::line(s); LOG.lock().unwrap().push(s.into()); }
/// What was tried and why it didn't work, for the page that explains it.
pub static LOG: Mutex<Vec<String>> = Mutex::new(vec![]);

fn input(_o: &Order, _tx: mpsc::Sender<Do>) -> Option<Running> {
    #[cfg(target_os = "linux")]
    { linux::keys::watch(_o.keys, move |n| { let _ = _tx.send(Do::Note(n, Instant::now())); }) }
    #[cfg(windows)]
    { win::keys::watch(_o.keys, _o.pointer, move |n| { let _ = _tx.send(Do::Note(n, Instant::now())); }) }
    #[cfg(not(any(windows, target_os = "linux")))]
    { None }
}

/// One file while it is written.
struct Take { film: Film, path: PathBuf, from: i64, /// Stretches that are left out: from, to.
    gaps: Vec<(i64, i64)>, hold: Option<i64>, end: Option<i64>, notes: std::io::BufWriter<std::fs::File>, waves: Vec<Wave>, reach: Vec<i64>, begun: bool }
/// The outline of a sound while it is written: the loudest of every hundredth of a second.
#[derive(Default)]
struct Wave { v: Vec<u8> }
impl Take {
    /// Where a beat comes to lie in the file; none if it is left out.
    fn beat(&self, t: i64) -> Option<i64> {
        if t < self.from || self.hold.is_some_and(|h| t >= h) || self.end.is_some_and(|e| t >= e) { return None; }
        let mut o = t - self.from;
        for g in &self.gaps { if t >= g.0 && t < g.1 { return None; } if t >= g.1 { o -= g.1 - g.0; } }
        Some(o)
    }
    fn note(&mut self, n: &Note, fps: i64) {
        let t = match n { Note::Mark(t) | Note::Move(t, ..) | Note::Click(t, ..) | Note::Key(t, _) => *t, Note::Size(..) => 0 };
        let Some(b) = self.beat(t * fps / 1_000_000) else { return };
        let by = t * fps / 1_000_000 - b;
        let t = (t - by * 1_000_000 / fps).max(0);
        let n = match n.clone() { Note::Mark(_) => Note::Mark(t), Note::Move(_, x, y) => Note::Move(t, x, y), Note::Click(_, k, x, y) => Note::Click(t, k, x, y), Note::Key(_, k) => Note::Key(t, k), x => x };
        let _ = self.notes.write_all(n.line().as_bytes());
    }
}
fn write(hall: Arc<Hall>, rx: mpsc::Receiver<Msg>, fps: i64, sounds: usize, again: f64, folder: PathBuf) {
    // The last moments: stream, packet, its time in seconds.
    let mut ring: VecDeque<(usize, Packet, f64)> = VecDeque::new();
    let mut size = 0u64;
    let mut notes: VecDeque<Note> = VecDeque::new();
    let mut take: Option<Take> = None;
    let mut wait: Vec<(Film, PathBuf, i64)> = vec![];
    let mut heard = vec![0i64; sounds];
    let mut picture_reach=-1i64;
    let mut told = Instant::now();
    let mut looked = Instant::now() - Duration::from_secs(9);
    let mut warned = false;
    let secs = |s: usize, p: &Packet| if s == 0 { p.pts() as f64 / fps as f64 } else { p.pts() as f64 / RATE as f64 };
    let mut done = false;
    let mut idle = 0;
    let mut replay: Option<std::thread::JoinHandle<()>> = None;
    const REPLAY_BUDGET: u64 = 384 << 20;
    while !done {
        let m = match rx.recv_timeout(Duration::from_millis(300)) { Ok(m) => { idle = 0; Some(m) } Err(mpsc::RecvTimeoutError::Timeout) => { idle += 1; None } Err(_) => Some(Msg::Quit) };
        let mut packet = None;
        match m {
            Some(Msg::Picture(p)) => { picture_reach=p.pts().max(picture_reach); packet = Some((0,p)); },
            Some(Msg::Sound(i, p)) => { heard[i] = p.pts() + 480; packet = Some((i + 1, p)); }
            Some(Msg::Note(n)) => { if let Some(t) = &mut take { t.note(&n, fps); } if again > 0.0 { notes.push_back(n); } }
            Some(Msg::Reset) => { ring.clear(); size = 0; notes.clear(); heard.fill(0); picture_reach=-1; }
            Some(Msg::Open { film, path, at, again: true, .. }) => { wait.push((film, path, at)); }
            Some(Msg::Open { film, path, at, again: false, size: s }) => {
                // The command side waits for Finalizing. Fail closed rather than
                // replacing an unfinished recording if a caller violates it.
                if take.is_some() { hall.say(|s| { s.error=Some("Previous recording is still finalizing".into()); s.on=false; }); continue; }
                log("a take begins");
                warned = false;
                match std::fs::File::create(path.with_extension("notes")) {
                    Ok(f) => { let mut t = Take { film, path, from: at, gaps: vec![], hold: None, end: None, notes: std::io::BufWriter::new(f), waves: (0..sounds).map(|_| Wave::default()).collect(), reach: vec![0; sounds], begun: false }; let _ = t.notes.write_all(Note::Size(s.0 as u32, s.1 as u32).line().as_bytes()); take = Some(t); }
                    Err(e) => hall.say(|s| { s.error = Some(e.to_string()); s.on = false; s.finalizing = false; }),
                }
            }
            Some(Msg::Hold(t)) => if let Some(x) = &mut take { x.hold = Some(t); },
            Some(Msg::Go(t)) => if let Some(x) = &mut take && let Some(h) = x.hold.take() { x.gaps.push((h, t)); },
            Some(Msg::Close(t)) => if let Some(x) = &mut take { x.end = Some(x.hold.map_or(t, |h| h.min(t))); } else { hall.say(|s| s.finalizing=false); },
            Some(Msg::Quit) => { done = true; }
            None => {}
        }
        if let Some((s, p)) = packet {
            if let Some(t) = &mut take {
                let at = if s == 0 { t.beat(p.pts()) } else { let b = p.pts() * fps / RATE; t.beat(b).map(|x| p.pts() - (b - x) * RATE / fps) };
                if let Some(at) = at && (t.begun || s > 0 || p.key()) {
                    if s == 0 { t.begun = true; } else { t.reach[s - 1] = p.pts(); t.waves[s - 1].v.push(p.peak()); }
                    let by = p.pts() - at;
                    if let Err(e) = t.film.write(s, p.earlier(by)) {
                        // What was written until now can still be used.
                        let (e, mut t) = (e.0, take.take().unwrap());
                        log(&format!("writing stopped: {e}"));
                        let _ = t.notes.flush();
                        let _ = t.film.finish();
                        let d = Done { path: t.path.clone(), moment: false, waves: vec![] };
                        hall.say(|s| { if t.begun { s.done.push(d); } s.error = Some(e); s.on = false; s.finalizing = false; });
                    }
                } else if s > 0 { t.reach[s - 1] = p.pts(); }
            }
            if again > 0.0 {
                let t = secs(s, &p);
                size += p.len() as u64;
                let key = s == 0 && p.key();
                ring.push_back((s, p, t));
                if key {
                    // Everything before the last whole picture that is old enough can go.
                    let old = ring.iter().filter(|x| x.0 == 0 && x.1.key() && x.2 <= t - again).map(|x| x.2).next_back();
                    if let Some(o) = old { while ring.front().is_some_and(|x| x.2 < o - 0.001) { let x = ring.pop_front().unwrap(); size -= x.1.len() as u64; } let us = (o * 1e6) as i64; while notes.front().is_some_and(|n| match n { Note::Mark(t) | Note::Move(t, ..) | Note::Click(t, ..) | Note::Key(t, _) => *t < us, _ => true }) { notes.pop_front(); } }
                }
                // Keep only independently decodable portions. A pathological
                // high-bitrate source must not expand the replay buffer without limit.
                while size > REPLAY_BUDGET {
                    let next = ring.iter().enumerate().skip(1).find(|(_, x)| x.0 == 0 && x.1.key()).map(|(i,_)|i);
                    if let Some(next) = next { for _ in 0..next { if let Some(x)=ring.pop_front(){size-=x.1.len() as u64;} } }
                    else { ring.clear(); notes.clear(); size=0; break; }
                }
                if let Some(front) = ring.front() { let us = (front.2 * 1e6) as i64; while notes.front().is_some_and(|n| match n { Note::Mark(t) | Note::Move(t,..) | Note::Click(t,..) | Note::Key(t,_) => *t < us, _ => true }) {notes.pop_front();} }
            }
        }
        if replay.as_ref().is_some_and(|j|j.is_finished()) { if let Some(j)=replay.take(){let _=j.join();} }
        let settled = |to: i64| idle > 1 || done || picture_reach >= to && heard.iter().all(|h| *h * fps >= to * RATE);
        while replay.is_none() && let Some(i) = wait.iter().position(|w| settled(w.2)) {
            let (film, path, to) = wait.remove(i);
            let end = to as f64 / fps as f64;
            let list: Vec<(usize, Packet, f64)> = ring.iter().filter(|x| x.2 < end).cloned().collect();
            let notes: Vec<Note> = notes.iter().cloned().collect();
            let h = hall.clone();
            let j = std::thread::spawn(move || { match moment(film, &path, list, notes, fps, end) { Ok(()) => h.say(|s| {s.done.push(Done { path, moment: true, waves: vec![] });s.replay_saving=false;}), Err(e) => { log(&e); let _ = std::fs::remove_file(&path); h.say(|s| {s.word = Some("That moment could not be saved");s.replay_saving=false;}); } } });
            if done { let _ = j.join(); } else { replay=Some(j); }
        }
        if take.as_ref().is_some_and(|t| t.end.is_some_and(|e| idle > 1 || done || picture_reach >= e && t.reach.iter().all(|r| (*r + 480) * fps >= e * RATE)) || done) {
            let mut t = take.take().unwrap();
            let _ = t.notes.flush();
            let begun = t.begun;
            let r = t.film.finish();
            log(&format!("the take ends: {}", r.as_ref().map_or_else(|e| e.0.clone(), |_| "all written".into())));
            if begun { let d = Done { path: t.path.clone(), moment: false, waves: t.waves.into_iter().map(|w| w.v).collect() }; hall.say(|s| { s.done.push(d); if let Err(e) = r { s.error = Some(e.0); } }); } else { for e in ["mkv", "notes"] { let _ = std::fs::remove_file(t.path.with_extension(e)); } }
            hall.say(|s|s.finalizing=false);
        }
        if told.elapsed().as_millis() > 250 {
            told = Instant::now();
            if let Some(t) = &mut take { let _ = t.notes.flush(); }
            if looked.elapsed().as_secs() >= 2 { looked = Instant::now(); let r = disk::room(&folder); hall.state.lock().unwrap().room = r; }
            let mut s = hall.state.lock().unwrap();
            s.kept_bytes = size;
            s.kept = match (ring.front(), ring.back()) { (Some(a), Some(b)) => (b.2 - a.2).min(again), _ => 0.0 };
            if let Some(t) = &take { s.bytes = t.film.size(); if let Some(b) = t.reach.first().map(|r| *r * fps / RATE).and_then(|b| t.beat(b)) { s.secs = b as f64 / fps as f64; } }
            if let Some(r) = s.room && take.is_some() {
                if r < 200 << 20 { s.word = Some("The disk is full, so the recording was finished"); if let Some(t) = &mut take && t.end.is_none() { t.end = Some(t.from.max(picture_reach)); s.on = false; s.finalizing = true; } }
                else if r < 2 << 30 && !warned { warned = true; s.word = Some("The disk is almost full"); }
            }
        }
    }
    if let Some(j) = replay { let _=j.join(); }
}
/// Writes the last moments into a file of their own.
fn moment(mut film: Film, path: &Path, list: Vec<(usize, Packet, f64)>, notes: Vec<Note>, fps: i64, end: f64) -> Result<(), String> {
    let first = list.iter().find(|x| x.0 == 0 && x.1.key()).ok_or("nothing was kept yet")?;
    let (t0, beat) = (first.2, first.1.pts());
    for (s, p, t) in &list { if *t < t0 - 0.0005 { continue; } film.write(*s, p.earlier(if *s == 0 { beat } else { beat * RATE / fps })).map_err(|e| e.0)?; }
    film.finish().map_err(|e| e.0)?;
    let us = (t0 * 1e6) as i64;
    let to = (end * 1e6) as i64;
    let s: String = notes.into_iter().filter_map(|n| { let t = match &n { Note::Mark(t) | Note::Move(t, ..) | Note::Click(t, ..) | Note::Key(t, _) => *t, _ => return None }; if t < us || t > to { return None; } let t = t - us; Some(match n { Note::Mark(_) => Note::Mark(t), Note::Move(_, x, y) => Note::Move(t, x, y), Note::Click(_, k, x, y) => Note::Click(t, k, x, y), Note::Key(_, k) => Note::Key(t, k), x => x }.line()) }).collect();
    let _ = std::fs::write(path.with_extension("notes"), s);
    Ok(())
}
