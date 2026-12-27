//! The small pictures and the outlines of sounds that are shown on the timeline. Made in the background, only for
//! what is in view, and quiet enough not to disturb the preview.
use crate::store;
use outtake_core::{Id, MediaKind};
use outtake_ff::{Reader, Want};
use std::{collections::{HashMap, HashSet, VecDeque}, path::{Path, PathBuf}, sync::{Arc, Condvar, Mutex}};

pub const W: usize = 160;
pub const H: usize = 90;
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Spot { pub media: Id, /// Microseconds.
    pub at: i64 }
#[derive(Clone)]
pub struct Small { pub w: usize, pub h: usize, pub rgba: Vec<u8> }
struct Wish { spot: Spot, path: PathBuf, kind: MediaKind, turn: i32 }
#[derive(Default)]
struct State { wishes: VecDeque<Wish>, going: HashSet<Spot>, done: Vec<(Spot, Option<Small>)>, quit: bool }
type Wake = Arc<dyn Fn() + Send + Sync>;
pub struct Strips { q: Arc<(Mutex<State>, Condvar)>, lines: Arc<Mutex<HashMap<(Id, usize), Option<Arc<Vec<u8>>>>>>, wake: Wake, asked: HashSet<Spot>, pub fails: HashSet<Id> }
impl Drop for Strips { fn drop(&mut self) { self.q.0.lock().unwrap().quit = true; self.q.1.notify_all(); } }

impl Strips {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Strips {
        let s = Strips { q: Arc::default(), lines: Arc::default(), wake: Arc::new(wake), asked: HashSet::new(), fails: HashSet::new() };
        for n in 0..2 { let (q, w) = (s.q.clone(), s.wake.clone()); let _ = std::thread::Builder::new().name(format!("strip-{n}")).spawn(move || work(&q, &w)); }
        s
    }
    /// Asks for a picture. The newest wishes are served first.
    pub fn ask(&mut self, spot: Spot, path: &str, kind: MediaKind, turn: i32) {
        if !self.asked.insert(spot) { return; }
        let mut s = self.q.0.lock().unwrap();
        s.wishes.push_front(Wish { spot, path: path.into(), kind, turn });
        while s.wishes.len() > 160 { if let Some(w) = s.wishes.pop_back() { self.asked.remove(&w.spot); } }
        drop(s);
        self.q.1.notify_one();
    }
    /// What has arrived since the last time.
    pub fn take(&mut self) -> Vec<(Spot, Option<Small>)> { let v = std::mem::take(&mut self.q.0.lock().unwrap().done); for (s, p) in &v { self.asked.remove(s); if p.is_none() { self.fails.insert(s.media); } } v }
    pub fn busy(&self) -> bool { let s = self.q.0.lock().unwrap(); !s.wishes.is_empty() || !s.going.is_empty() }
    /// The outline of a sound; None until it is known.
    pub fn line(&mut self, media: Id, path: &str, stream: usize) -> Option<Arc<Vec<u8>>> {
        let k = (media, stream);
        let mut l = self.lines.lock().unwrap();
        if let Some(v) = l.get(&k) { return v.clone(); }
        l.insert(k, None);
        let (lines, wake, path) = (self.lines.clone(), self.wake.clone(), PathBuf::from(path));
        let _ = std::thread::Builder::new().name("outline".into()).spawn(move || { slowly(); let v = outline(&path, stream); lines.lock().unwrap().insert(k, Some(Arc::new(v))); wake(); });
        None
    }
    pub fn forget(&mut self, media: Id) { self.lines.lock().unwrap().retain(|k, _| k.0 != media); self.asked.retain(|s| s.media != media); self.fails.remove(&media); }
}
/// Everything here can wait for what is being looked at.
pub(crate) fn slowly() { #[cfg(target_os = "linux")] unsafe { libc::setpriority(libc::PRIO_PROCESS, libc::syscall(libc::SYS_gettid) as u32, 12); } }
/// Kept on the disk, since a long recording takes a while to listen to.
fn shelf(path: &Path, stream: usize) -> (PathBuf, PathBuf) {
    let key = std::fs::metadata(path).map(|m| format!("{}|{stream}|{}|{:?}", path.display(), m.len(), m.modified().ok())).unwrap_or_default();
    let dir = store::cache().join("waves");
    let file = dir.join(format!("{:016x}", store::hash(&key)));
    (dir, file)
}
/// A recording knows its outlines already when it is finished.
pub fn keep_outline(path: &Path, stream: usize, v: &[u8]) { let (d, f) = shelf(path, stream); let _ = std::fs::create_dir_all(d); let _ = std::fs::write(f, v); }
pub fn outline(path: &Path, stream: usize) -> Vec<u8> {
    let (dir, file) = shelf(path, stream);
    if let Ok(v) = std::fs::read(&file) { return v; }
    let v = outtake_sound::listen::outline(path, stream, &|| false).unwrap_or_default();
    if v.len() > 500 { let _ = std::fs::create_dir_all(&dir); let _ = std::fs::write(file, &v); }
    v
}
fn work(q: &(Mutex<State>, Condvar), wake: &Wake) {
    slowly();
    let mut open: Vec<(PathBuf, Reader)> = vec![];
    loop {
        let w = {
            let mut s = q.0.lock().unwrap();
            loop {
                if s.quit { return; }
                // Rather one of a file that is open already.
                let i = s.wishes.iter().take(24).position(|w| open.iter().any(|o| o.0 == w.path)).unwrap_or(0);
                if let Some(w) = s.wishes.remove(i) { s.going.insert(w.spot); break w; }
                let (n, t) = q.1.wait_timeout(s, std::time::Duration::from_secs(10)).unwrap();
                s = n;
                if t.timed_out() { open.clear(); }
            }
        };
        let p = small(&w, &mut open);
        let mut s = q.0.lock().unwrap();
        s.going.remove(&w.spot);
        s.done.push((w.spot, p));
        drop(s);
        wake();
    }
}
fn small(w: &Wish, open: &mut Vec<(PathBuf, Reader)>) -> Option<Small> {
    if w.kind == MediaKind::Vector { let i = outtake_render::raster::vector(&std::fs::read(&w.path).ok()?, W as f32)?; return Some(shrink(i.w as usize, i.h as usize, i.data, true)); }
    let n = match open.iter().position(|o| o.0 == w.path) {
        Some(n) => n,
        None => { if open.len() > 3 { open.remove(0); } let fit = if w.turn % 180 != 0 { (H * 2, W * 2) } else { (W * 2, H * 2) }; open.push((w.path.clone(), Reader::open(&w.path, Want { fit: Some(fit), threads: 1, rgba: true, card: false }).ok()?)); open.len() - 1 }
    };
    let r = &mut open[n].1;
    let f = if w.kind == MediaKind::Image { r.at(0) } else { r.near(w.spot.at) }.ok()??;
    let (d, s) = f.plane(0);
    let v: Vec<u8> = (0..f.h).flat_map(|y| &d[y * s..][..f.w * 4]).copied().collect();
    let (fw, fh, v) = turned(f.w, f.h, v, w.turn);
    Some(shrink(fw, fh, v, false))
}
fn turned(w: usize, h: usize, v: Vec<u8>, turn: i32) -> (usize, usize, Vec<u8>) {
    let t = turn.rem_euclid(360) / 90;
    if t == 0 { return (w, h, v); }
    let (nw, nh) = if t == 2 { (w, h) } else { (h, w) };
    let mut o = vec![0; v.len()];
    for y in 0..nh { for x in 0..nw { let (sx, sy) = match t { 1 => (y, h - 1 - x), 2 => (w - 1 - x, h - 1 - y), _ => (w - 1 - y, x) }; let (a, b) = ((y * nw + x) * 4, (sy * w + sx) * 4); o[a..a + 4].copy_from_slice(&v[b..b + 4]); } }
    (nw, nh, o)
}
/// Into the little space there is, every pixel the average of what it stands for.
fn shrink(w: usize, h: usize, v: Vec<u8>, dressed: bool) -> Small {
    let k = (W as f32 / w as f32).min(H as f32 / h as f32).min(1.0);
    let (nw, nh) = (((w as f32 * k).round() as usize).max(1), ((h as f32 * k).round() as usize).max(1));
    let mut o = vec![0u8; nw * nh * 4];
    for y in 0..nh { for x in 0..nw {
        let (x0, x1, y0, y1) = (x * w / nw, ((x + 1) * w).div_ceil(nw).min(w), y * h / nh, ((y + 1) * h).div_ceil(nh).min(h));
        let mut s = [0u32; 4];
        for j in y0..y1 { for i in x0..x1 { let p = &v[(j * w + i) * 4..][..4]; let a = p[3] as u32; for c in 0..3 { s[c] += if dressed { p[c] as u32 * 255 } else { p[c] as u32 * a }; } s[3] += a; } }
        let n = ((x1 - x0) * (y1 - y0)) as u32;
        let q = &mut o[(y * nw + x) * 4..][..4];
        for c in 0..3 { q[c] = (s[c] / n / 255) as u8; }
        q[3] = (s[3] / n) as u8;
    } }
    Small { w: nw, h: nh, rgba: o }
}
