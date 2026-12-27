//! The camera: a film of its own beside the recording, so that it can be moved and cut freely later.
use crate::{Codec, Raw, run};
use outtake_ff::{Box_, Film, Rate, Shape, VideoOut};
use std::{path::PathBuf, sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, Ordering::Relaxed}}, time::{Duration, Instant}};

/// What the camera saw last.
pub type Seen = Arc<Mutex<Option<Arc<Raw>>>>;
/// The way from the lens to here, in pictures.
const BEHIND: i64 = 2;
const FPS: i64 = 30;

enum Want { Nothing, File(PathBuf, Instant), Hold, Quit }
/// An open camera.
pub struct Cam { pub seen: Seen, pub w: usize, pub h: usize, desk: Arc<(Mutex<Want>, Condvar)>, stop: Arc<AtomicBool>, join: Option<std::thread::JoinHandle<()>>, _device: Box<dyn std::any::Any + Send> }
impl Cam {
    pub fn open(id: &str) -> Result<Cam, String> {
        let seen: Seen = Default::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (w, h, device) = here::open(id, seen.clone(), stop.clone())?;
        let desk = Arc::new((Mutex::new(Want::Nothing), Condvar::new()));
        let (s, d) = (seen.clone(), desk.clone());
        let join = std::thread::Builder::new().name("camera".into()).spawn(move || work(s, d, w, h)).map_err(|e| e.to_string())?;
        Ok(Cam { seen, w, h, desk, stop, join: Some(join), _device: device })
    }
    fn say(&self, w: Want) { *self.desk.0.lock().unwrap() = w; self.desk.1.notify_all(); }
    /// Films into this file, or goes on with it after a pause.
    pub fn film(&self, p: PathBuf, from: Instant) { self.say(Want::File(p, from)); }
    pub fn hold(&self) { self.say(Want::Hold); }
    pub fn end(&self) { self.say(Want::Nothing); }
}
impl Drop for Cam { fn drop(&mut self) { self.say(Want::Quit); self.stop.store(true, Relaxed); if let Some(j) = self.join.take() { let _ = j.join(); } } }
/// The cameras of this computer: id and name.
pub fn list() -> Vec<(String, String)> { here::list() }

fn work(seen: Seen, desk: Arc<(Mutex<Want>, Condvar)>, w: usize, h: usize) {
    let shape = Shape { w, h, fps: (FPS as i32, 1), rate: Rate::Look(23), gop: FPS as i32, live: true };
    let mut open: Option<(VideoOut, Film, PathBuf, i64)> = None;
    // Since when it films without a break, and at which picture that was.
    let mut since: Option<(Instant, i64)> = None;
    loop {
        let mut g = desk.0.lock().unwrap();
        if matches!(*g, Want::Nothing | Want::Hold) && (since.is_some() || open.is_some() && matches!(*g, Want::Nothing)) {
            since = None;
            if matches!(*g, Want::Nothing) && let Some((mut e, mut f, _, _)) = open.take() { drop(g); for p in e.end().unwrap_or_default() { let _ = f.write(0, p); } let _ = f.finish(); continue; }
        }
        match &*g {
            Want::Quit => { if let Some((mut e, mut f, _, _)) = open.take() { for p in e.end().unwrap_or_default() { let _ = f.write(0, p); } let _ = f.finish(); } return; }
            Want::Nothing | Want::Hold => { drop(desk.1.wait_timeout(g, Duration::from_millis(500)).unwrap()); continue; }
            Want::File(p, from) => {
                let (p, from) = (p.clone(), *from);
                if open.as_ref().is_none_or(|o| o.2 != p) {
                    drop(g);
                    let make = || -> Result<(VideoOut, Film), String> {
                        let e = run::best(Codec::H264).ok().and_then(|m| VideoOut::open(m.0, Codec::H264, shape, None).ok()).map_or_else(|| VideoOut::best(Codec::H264, shape).map(|x| x.0).map_err(|e| e.0), Ok)?;
                        let mut f = Film::create(&p, Box_::Mkv).map_err(|e| e.0)?;
                        f.picture(&e).map_err(|e| e.0)?;
                        f.begin().map_err(|e| e.0)?;
                        Ok((e, f))
                    };
                    match make() { Ok((e, f)) => { open = Some((e, f, p, 0)); since = Some((from, -BEHIND)); } Err(e) => { run::log(&format!("camera: {e}")); *desk.0.lock().unwrap() = Want::Nothing; } }
                    continue;
                }
                drop(g);
                if since.is_none() { since = Some((from, open.as_ref().unwrap().3)); }
            }
        }
        let (from, first) = since.unwrap();
        let o = open.as_mut().unwrap();
        // The number this moment has; what is already written stays.
        let n = first + (from.elapsed().as_secs_f64() * FPS as f64) as i64;
        if n >= o.3 && n >= 0 && let Some(s) = seen.lock().unwrap().clone() {
            let mut f = s.again();
            f.set_pts(n);
            let whole = o.3 == 0;
            match o.0.send(&f, whole) { Ok(v) => for p in v { let _ = o.1.write(0, p); }, Err(e) => run::log(&format!("camera: {}", e.0)) }
            o.3 = n + 1;
        }
        let next = from + Duration::from_secs_f64((o.3.max(n + 1) - first) as f64 / FPS as f64 + 0.001);
        std::thread::sleep(next.saturating_duration_since(Instant::now()).min(Duration::from_millis(40)));
    }
}

#[cfg(target_os = "linux")]
mod here {
    use super::*;
    use outtake_ff::Still;
    use std::{fs::File, os::{fd::AsRawFd, unix::fs::OpenOptionsExt}};
    const CAP: u64 = 0x8068_5600;
    const KINDS: u64 = 0xC040_5602;
    const SET: u64 = 0xC0D0_5605;
    const ROOM: u64 = 0xC014_5608;
    const WHERE: u64 = 0xC058_5609;
    const GIVE: u64 = 0xC058_560F;
    const TAKE: u64 = 0xC058_5611;
    const ON: u64 = 0x4004_5612;
    const PACE: u64 = 0xC0CC_5616;
    fn ask(f: &File, what: u64, b: &mut [u32]) -> bool { loop { let r = unsafe { libc::ioctl(f.as_raw_fd(), what as _, b.as_mut_ptr()) }; if r >= 0 { return true; } if std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) { return false; } } }
    fn four(s: &[u8; 4]) -> u32 { u32::from_le_bytes(*s) }
    fn door(id: &str) -> std::io::Result<File> { std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(id) }
    pub fn list() -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = std::fs::read_dir("/dev").into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("video")).filter_map(|e| {
            let id = e.path().to_string_lossy().to_string();
            let f = door(&id).ok()?;
            let mut c = [0u32; 26];
            if !ask(&f, CAP, &mut c) { return None; }
            // What this very door can do: give pictures, by way of shared memory.
            let can = if c[21] & 0x8000_0000 != 0 { c[22] } else { c[21] };
            if can & 1 == 0 || can & 0x0400_0000 == 0 { return None; }
            let name: Vec<u8> = c[4..12].iter().flat_map(|w| w.to_le_bytes()).take_while(|b| *b != 0).collect();
            Some((id, String::from_utf8_lossy(&name).to_string()))
        }).collect();
        v.sort();
        // One camera often has several doors with the same name; the first is the one with pictures.
        let mut seen = vec![];
        v.retain(|x| { let new = !seen.contains(&x.1); seen.push(x.1.clone()); new });
        v
    }
    struct Map(*mut u8, usize);
    unsafe impl Send for Map {}
    impl Drop for Map { fn drop(&mut self) { unsafe { libc::munmap(self.0.cast(), self.1); } } }
    pub fn open(id: &str, seen: Seen, stop: Arc<AtomicBool>) -> Result<(usize, usize, Box<dyn std::any::Any + Send>), String> {
        let id = if id.is_empty() { list().first().ok_or("No camera is connected")?.0.clone() } else { id.to_string() };
        let f = door(&id).map_err(|e| e.to_string())?;
        let mut kinds = vec![];
        for i in 0..32 { let mut k = [0u32; 16]; (k[0], k[1]) = (i, 1); if !ask(&f, KINDS, &mut k) { break; } kinds.push(k[11]); }
        let jpeg = kinds.contains(&four(b"MJPG"));
        let mut x = [0u32; 52];
        let mut set = |w: u32, h: u32, k: u32| { x = [0; 52]; x[0] = 1; (x[2], x[3], x[4], x[5]) = (w, h, k, 1); ask(&f, SET, &mut x) && x[4] == k };
        if !(jpeg && set(1280, 720, four(b"MJPG"))) && !set(640, 480, four(b"YUYV")) { return Err("This camera speaks a language I don't know".into()); }
        let jpeg = x[4] == four(b"MJPG");
        let (w, h, stride) = (x[2] as usize & !1, x[3] as usize & !1, (x[6] as usize).max(x[2] as usize * 2));
        let mut p = [0u32; 51];
        (p[0], p[3], p[4]) = (1, 1, 30);
        ask(&f, PACE, &mut p);
        let mut r = [0u32; 5];
        (r[0], r[1], r[2]) = (4, 1, 1);
        if !ask(&f, ROOM, &mut r) || r[0] < 2 { return Err("The camera is used by another program".into()); }
        let mut maps = vec![];
        for i in 0..r[0] {
            let mut b = [0u32; 22];
            (b[0], b[1], b[15]) = (i, 1, 1);
            if !ask(&f, WHERE, &mut b) { return Err("The camera shares no memory".into()); }
            let len = b[18] as usize;
            let m = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, f.as_raw_fd(), b[16] as i64) };
            if m == libc::MAP_FAILED { return Err("The camera shares no memory".into()); }
            maps.push(Map(m.cast(), len));
            if !ask(&f, GIVE, &mut b) { return Err("The camera takes no memory".into()); }
        }
        if !ask(&f, ON, &mut [1]) { return Err("The camera is used by another program".into()); }
        let mut still = Still::new(w, h).map_err(|e| e.0)?;
        std::thread::Builder::new().name("lens".into()).spawn(move || {
            while !stop.load(Relaxed) {
                let mut q = libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                if unsafe { libc::poll(&mut q, 1, 300) } <= 0 { continue; }
                let mut b = [0u32; 22];
                (b[1], b[15]) = (1, 1);
                if !ask(&f, TAKE, &mut b) { if q.revents & (libc::POLLERR | libc::POLLHUP) != 0 { *seen.lock().unwrap() = None; return; } continue; }
                if let Some(m) = maps.get(b[0] as usize) {
                    let d = unsafe { std::slice::from_raw_parts(m.0, (b[2] as usize).min(m.1)) };
                    let r = if jpeg { still.jpeg(d) } else { still.yuyv(d, w, h, stride) };
                    if let Ok(r) = r { *seen.lock().unwrap() = Some(Arc::new(r)); }
                }
                ask(&f, GIVE, &mut b);
            }
            drop(maps);
        }).map_err(|e| e.to_string())?;
        Ok((w, h, Box::new(())))
    }
}
#[cfg(windows)]
mod here {
    use super::*;
    pub fn list() -> Vec<(String, String)> { crate::win::cam::list() }
    pub fn open(id: &str, seen: Seen, stop: Arc<AtomicBool>) -> Result<(usize, usize, Box<dyn std::any::Any + Send>), String> { crate::win::cam::open(id, seen, stop) }
}
#[cfg(not(any(windows, target_os = "linux")))]
mod here {
    use super::*;
    pub fn list() -> Vec<(String, String)> { vec![] }
    pub fn open(_: &str, _: Seen, _: Arc<AtomicBool>) -> Result<(usize, usize, Box<dyn std::any::Any + Send>), String> { Err("not on this system".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn films_beside_with_a_pause() {
        let dir = std::env::temp_dir().join(format!("outtake-cam-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut still = outtake_ff::Still::new(320, 240).unwrap();
        let raw = still.yuyv(&[[120u8, 100, 120, 160]; 160 * 240].concat(), 320, 240, 640).unwrap();
        let seen: Seen = Arc::new(Mutex::new(Some(Arc::new(raw))));
        let desk = Arc::new((Mutex::new(Want::Nothing), Condvar::new()));
        let (s, d) = (seen.clone(), desk.clone());
        let j = std::thread::spawn(move || work(s, d, 320, 240));
        let say = |w| { *desk.0.lock().unwrap() = w; desk.1.notify_all(); };
        let f = dir.join("x.cam.mkv");
        run::best(Codec::H264).unwrap();
        say(Want::File(f.clone(), Instant::now()));
        std::thread::sleep(Duration::from_millis(900));
        say(Want::Hold);
        std::thread::sleep(Duration::from_millis(500));
        say(Want::File(f.clone(), Instant::now()));
        std::thread::sleep(Duration::from_millis(600));
        say(Want::Quit);
        j.join().unwrap();
        let p = outtake_ff::probe(&f).unwrap();
        assert!((1.3..1.6).contains(&(p.long as f64 / 1e6)), "{}", p.long);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
