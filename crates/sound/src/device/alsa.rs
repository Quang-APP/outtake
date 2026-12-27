//! For a system without a sound server: the kernel's own sound through the system's library, loaded only then.

use super::{Gone, Hear, Play, Running};
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}};

struct Lib {
    set: unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int,
    write: unsafe extern "C" fn(*mut c_void, *const c_void, c_ulong) -> c_long,
    read: unsafe extern "C" fn(*mut c_void, *mut c_void, c_ulong) -> c_long,
    recover: unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
}
struct Pcm(*mut c_void, Lib);
unsafe impl Send for Pcm {}
impl Drop for Pcm { fn drop(&mut self) { unsafe { (self.1.close)(self.0); } } }
struct End(Arc<AtomicBool>);
impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); } }

fn open(mic: bool, ch: c_uint) -> Result<Pcm, String> {
    unsafe {
        let lib = libc::dlopen(c"libasound.so.2".as_ptr(), libc::RTLD_NOW);
        if lib.is_null() { return Err("no sound system was found".into()); }
        macro_rules! f { ($n:literal) => {{ let p = libc::dlsym(lib, $n.as_ptr()); if p.is_null() { return Err("the sound library is too old".into()); } std::mem::transmute::<*mut c_void, _>(p) }} }
        let begin: unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int = f!(c"snd_pcm_open");
        let l = Lib { set: f!(c"snd_pcm_set_params"), write: f!(c"snd_pcm_writei"), read: f!(c"snd_pcm_readi"), recover: f!(c"snd_pcm_recover"), close: f!(c"snd_pcm_close") };
        let mut p = std::ptr::null_mut();
        if begin(&mut p, c"default".as_ptr(), mic as c_int, 0) < 0 { return Err("no such sound device".into()); }
        let p = Pcm(p, l);
        // 14: numbers with a point, little end first. 3: the channels in turn. 40 ms wait in it.
        if (p.1.set)(p.0, 14, 3, ch, 48_000, 1, 40_000) < 0 { return Err("the sound device can't do this".into()); }
        Ok(p)
    }
}
fn run(p: Pcm, mut step: impl FnMut(&Pcm) -> c_long + Send + 'static, gone: Gone) -> Result<Running, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let end = End(stop.clone());
    std::thread::Builder::new().name("sound-alsa".into()).spawn(move || {
        while !stop.load(Relaxed) { let n = step(&p); if n < 0 && unsafe { (p.1.recover)(p.0, n as c_int, 1) } < 0 { if !stop.load(Relaxed) { gone("the sound device is gone".into()); } return; } }
    }).map_err(|e| e.to_string())?;
    Ok(Running(Box::new(end)))
}
pub fn record(mut f: Hear, gone: Gone) -> Result<Running, String> {
    let (mut b, mut s) = (vec![0f32; 480], super::Steps::new(480));
    run(open(true, 1)?, move |p| { let n = unsafe { (p.1.read)(p.0, b.as_mut_ptr().cast(), 480) }; if n > 0 { s.add(b[..n as usize].iter().copied(), &mut *f); } n }, gone)
}
pub fn play(mut f: Play, gone: Gone) -> Result<Running, String> {
    let (mut b, mut at) = (vec![0f32; 960], 960);
    run(open(false, 2)?, move |p| {
        if at >= 960 { f(&mut b); at = 0; }
        let n = unsafe { (p.1.write)(p.0, b[at..].as_ptr().cast(), ((960 - at) / 2) as c_ulong) };
        if n > 0 { at += n as usize * 2; }
        n
    }, gone)
}
