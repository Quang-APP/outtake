//! Pictures from a Wayland desktop. They come through PipeWire, best as a piece of the card's own memory, else through
//! plain memory. The library is opened when it is needed, so the app starts on systems without it.
use crate::{cpu::{Arrow, Mill, Pixels}, linux::gl, run::log, *};
use std::{ffi::{CStr, c_char, c_int, c_void}, os::fd::{IntoRawFd, OwnedFd}, ptr::{null, null_mut}, sync::OnceLock};

type P = *mut c_void;
#[repr(C)]
struct Hook { next: P, prev: P, funcs: *const c_void, data: P, removed: P, private: P }
#[repr(C)]
#[derive(Clone, Copy)]
struct Events { version: u32, destroy: P, state_changed: Option<unsafe extern "C" fn(P, c_int, c_int, *const c_char)>, control_info: P, io_changed: P, param_changed: Option<unsafe extern "C" fn(P, u32, *const c_void)>, add_buffer: P, remove_buffer: P, process: Option<unsafe extern "C" fn(P)>, drained: P, command: P, trigger_done: P }
#[repr(C)]
struct Buffer { buffer: *mut SpaBuffer, user: P, size: u64, requested: u64 }
#[repr(C)]
struct SpaBuffer { metas_n: u32, datas_n: u32, metas: *mut Meta, datas: *mut Data }
#[repr(C)]
struct Meta { kind: u32, size: u32, data: P }
#[repr(C)]
struct Data { kind: u32, flags: u32, fd: i64, offset: u32, size: u32, data: *mut u8, chunk: *mut Chunk }
#[repr(C)]
struct Chunk { offset: u32, size: u32, stride: i32, flags: i32 }
#[repr(C)]
struct Cursor { id: u32, flags: u32, x: i32, y: i32, hot_x: i32, hot_y: i32, bitmap: u32 }
#[repr(C)]
struct Bitmap { format: u32, w: u32, h: u32, stride: i32, offset: u32 }

macro_rules! lib { ($($n:ident: fn($($a:ty),*) $(-> $r:ty)?;)*) => {
    #[allow(non_snake_case)]
    struct Lib { $($n: unsafe extern "C" fn($($a),*) $(-> $r)?,)* _l: libloading::Library }
    fn lib() -> Result<&'static Lib, String> {
        static L: OnceLock<Result<Lib, String>> = OnceLock::new();
        L.get_or_init(|| unsafe {
            let l = libloading::Library::new("libpipewire-0.3.so.0").map_err(|_| "PipeWire is not installed on this computer".to_string())?;
            $(let $n = *l.get::<unsafe extern "C" fn($($a),*) $(-> $r)?>(concat!(stringify!($n), "\0").as_bytes()).map_err(|e| e.to_string())?;)*
            let l = Lib { $($n,)* _l: l };
            (l.pw_init)(null_mut(), null_mut());
            Ok(l)
        }).as_ref().map_err(|e| e.clone())
    }
} }
lib! {
    pw_init: fn(P, P);
    pw_thread_loop_new: fn(*const c_char, P) -> P;
    pw_thread_loop_get_loop: fn(P) -> P;
    pw_thread_loop_start: fn(P) -> c_int;
    pw_thread_loop_stop: fn(P);
    pw_thread_loop_destroy: fn(P);
    pw_thread_loop_lock: fn(P);
    pw_thread_loop_unlock: fn(P);
    pw_context_new: fn(P, P, usize) -> P;
    pw_context_destroy: fn(P);
    pw_context_connect_fd: fn(P, c_int, P, usize) -> P;
    pw_context_connect: fn(P, P, usize) -> P;
    pw_core_disconnect: fn(P) -> c_int;
    pw_properties_new_string: fn(*const c_char) -> P;
    pw_stream_new: fn(P, *const c_char, P) -> P;
    pw_stream_destroy: fn(P);
    pw_stream_add_listener: fn(P, *mut Hook, *const Events, P);
    pw_stream_connect: fn(P, c_int, u32, c_int, *const *const c_void, u32) -> c_int;
    pw_stream_update_params: fn(P, *const *const c_void, u32) -> c_int;
    pw_stream_dequeue_buffer: fn(P) -> *mut Buffer;
    pw_stream_queue_buffer: fn(P, *mut Buffer) -> c_int;
}

/// Writes the small boxes in which PipeWire talks about formats.
#[derive(Default)]
struct Pod(Vec<u8>);
const ID: u32 = 3;
const INT: u32 = 4;
const LONG: u32 = 5;
const RECT: u32 = 10;
const FRACTION: u32 = 11;
impl Pod {
    fn u32(&mut self, n: u32) { self.0.extend(n.to_le_bytes()); }
    fn pad(&mut self) { while !self.0.len().is_multiple_of(8) { self.0.push(0); } }
    fn object(kind: u32, id: u32) -> Pod { let mut p = Pod(vec![]); p.u32(0); p.u32(15); p.u32(kind); p.u32(id); p }
    fn key(&mut self, k: u32, flags: u32) { self.u32(k); self.u32(flags); }
    fn one(&mut self, k: u32, kind: u32, v: &[u8]) { self.key(k, 0); self.u32(v.len() as u32); self.u32(kind); self.0.extend(v); self.pad(); }
    fn id(&mut self, k: u32, v: u32) { self.one(k, ID, &v.to_le_bytes()); }
    fn int(&mut self, k: u32, v: u32) { self.one(k, INT, &v.to_le_bytes()); }
    /// how: 1 a range, 3 a list, 4 flags. The first value is the one that is liked best.
    fn choice(&mut self, k: u32, flags: u32, how: u32, kind: u32, all: &[Vec<u8>]) {
        self.key(k, flags);
        let one = all[0].len();
        self.u32((16 + one * all.len()) as u32);
        self.u32(19);
        for n in [how, 0, one as u32, kind] { self.u32(n); }
        for v in all { self.0.extend(v); }
        self.pad();
    }
    fn done(mut self) -> Vec<u64> { let n = self.0.len() as u32 - 8; self.0[..4].copy_from_slice(&n.to_le_bytes()); self.pad(); self.0.chunks(8).map(|c| { let mut b = [0; 8]; b[..c.len()].copy_from_slice(c); u64::from_le_bytes(b) }).collect() }
}
fn pair(a: u32, b: u32) -> Vec<u8> { [a.to_le_bytes(), b.to_le_bytes()].concat() }
/// The values of an object, by key. A choice gives its first one.
unsafe fn read(p: *const c_void) -> Vec<(u32, u32, Vec<u8>)> {
    unsafe {
        let n = (p as *const u32).read() as usize;
        let b = std::slice::from_raw_parts((p as *const u8).add(8), n);
        let u = |i: usize| b.get(i..i + 4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()));
        let mut v = vec![];
        let mut i = 8;
        while i + 16 <= n {
            let (k, size, kind) = (u(i), u(i + 8) as usize, u(i + 12));
            let body = i + 16;
            if kind == 19 { let (one, kind) = (u(body + 8) as usize, u(body + 12)); v.push((k, kind, b.get(body + 16..body + 16 + one).unwrap_or(&[]).to_vec())); }
            else { v.push((k, kind, b.get(body..body + size).unwrap_or(&[]).to_vec())); }
            i = body + size.next_multiple_of(8);
        }
        v
    }
}

/// How dots can lie in memory, as PipeWire counts them, with what the card calls it: BGRx, RGBx, BGRA, RGBA.
const FORMS: [(u32, u32, bool); 4] = [(8, gl::fourcc(b"XR24"), false), (7, gl::fourcc(b"XB24"), true), (12, gl::fourcc(b"AR24"), false), (11, gl::fourcc(b"AB24"), true)];
fn format(f: usize, mods: Option<&[u64]>, fps: i32) -> Vec<u64> {
    let mut p = Pod::object(0x40003, 3);
    p.id(1, 2);
    p.id(2, 1);
    p.id(0x20001, FORMS[f].0);
    if let Some(m) = mods { let mut l: Vec<Vec<u8>> = vec![m[0].to_le_bytes().to_vec()]; l.extend(m.iter().map(|m| m.to_le_bytes().to_vec())); p.choice(0x20002, 0x18, 3, LONG, &l); }
    p.choice(0x20003, 0, 1, RECT, &[pair(1920, 1080), pair(1, 1), pair(16384, 16384)]);
    p.choice(0x20004, 0, 1, FRACTION, &[pair(0, 1), pair(0, 1), pair(360, 1)]);
    p.choice(0x20005, 0, 1, FRACTION, &[pair(fps as u32, 1), pair(1, 1), pair(fps as u32, 1)]);
    p.done()
}

struct Inner {
    lib: &'static Lib, stream: P, sink: Arc<dyn Sink>, plan: Plan,
    /// What the card can take in: one list of layouts for each way the dots can lie.
    eye: Option<gl::Eye>, mods: Vec<Vec<u64>>,
    form: usize, w: usize, h: usize, card: bool, layout: u64, told: bool, arrow: Arrow, mill: Option<Mill>, last: Option<Arc<Raw>>, bare: Option<Arc<Raw>>, tries: u32, last_at: Instant,
}
impl Inner {
    fn offers(&self) -> Vec<Vec<u64>> {
        let mut v = vec![];
        if self.eye.is_some() { for f in 0..FORMS.len() { if !self.mods[f].is_empty() { v.push(format(f, Some(&self.mods[f]), self.plan.fps)); } } }
        for f in 0..FORMS.len() { v.push(format(f, None, self.plan.fps)); }
        v
    }
    fn offer(&self) { let v = self.offers(); let l: Vec<*const c_void> = v.iter().map(|p| p.as_ptr().cast()).collect(); unsafe { (self.lib.pw_stream_update_params)(self.stream, l.as_ptr(), l.len() as u32); } }
    unsafe fn agreed(&mut self, p: *const c_void) {
        unsafe {
            let f = read(p);
            let get = |k: u32| f.iter().find(|x| x.0 == k).map(|x| x.2.clone());
            let n = |b: &[u8], i: usize| b.get(i * 4..i * 4 + 4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()));
            let Some(size) = get(0x20003) else { return };
            (self.w, self.h) = (n(&size, 0) as usize, n(&size, 1) as usize);
            self.form = get(0x20001).and_then(|b| FORMS.iter().position(|x| x.0 == n(&b, 0))).unwrap_or(0);
            let m = get(0x20002);
            self.card = m.is_some();
            self.layout = m.and_then(|b| b.try_into().ok()).map_or(0, u64::from_le_bytes);
            log(&format!("the desktop gives {}x{}, {}", self.w, self.h, if self.card { "on the card" } else { "through memory" }));
            let mut b = Pod::object(0x40004, 5);
            b.choice(1, 0, 1, INT, &[8u32, 3, 16].map(|n| n.to_le_bytes().to_vec()));
            if !self.card { b.int(2, 1); b.int(3, (self.w * self.h * 4) as u32); b.int(4, self.w as u32 * 4); }
            // Memory by file, by pointer, or a piece of the card.
            b.choice(6, 0, 4, INT, &[(if self.card { 1u32 << 3 } else { 1 << 1 | 1 << 2 }).to_le_bytes().to_vec()]);
            let b = b.done();
            let mut c = Pod::object(0x40005, 6);
            c.id(1, 5);
            let room = |n: u32| 28 + 20 + n * n * 4;
            c.choice(2, 0, 1, INT, &[room(64), room(1), room(384)].map(|n| n.to_le_bytes().to_vec()));
            let c = c.done();
            let l: [*const c_void; 2] = [b.as_ptr().cast(), c.as_ptr().cast()];
            (self.lib.pw_stream_update_params)(self.stream, l.as_ptr(), 2);
            if !self.told {
                let [_, _, cw, ch] = Mill::part(self.plan.crop, self.w, self.h);
                let (w, h) = fit(cw as u32, ch as u32, self.plan.high);
                self.mill = Some(Mill::new(w, h, self.plan.crop));
                let mut pool = None;
                let mut way = "the desktop, through memory".to_string();
                if self.card && let Some(e) = &mut self.eye { match e.size(w, h, self.plan.card) { Ok((p, s)) => { pool = p; way = s; } Err(x) => { log(&x); self.without_card(); return; } } }
                self.told = true;
                self.sink.ready(Ready { w, h, pool, way });
            }
        }
    }
    /// The card can't take the pictures in after all: ask for plain memory.
    fn without_card(&mut self) { self.eye = None; self.offer(); }
    unsafe fn frame(&mut self) {
        unsafe {
            // Only the newest counts.
            let mut b = (self.lib.pw_stream_dequeue_buffer)(self.stream);
            if b.is_null() { return; }
            loop { let n = (self.lib.pw_stream_dequeue_buffer)(self.stream); if n.is_null() { break; } self.pointer(&*(*b).buffer); (self.lib.pw_stream_queue_buffer)(self.stream, b); b = n; }
            let s = &*(*b).buffer;
            let moved = self.pointer(s);
            let d = &*s.datas;
            let good = s.datas_n > 0 && !d.chunk.is_null() && (*d.chunk).flags & 1 == 0 && ((*d.chunk).size > 0 || d.kind == 3 && !moved);
            let r = if self.told { self.take(s, good) } else { Ok(()) };
            (self.lib.pw_stream_queue_buffer)(self.stream, b);
            if let Err(e) = r { self.tries += 1; if self.tries < 4 { log(&e); } if self.tries == 3 && self.card { self.without_card(); } }
        }
    }
    fn spot(&self) -> Option<(f32, f32)> {
        if !self.arrow.on { return None; }
        let [x, y, w, h] = Mill::part(self.plan.crop, self.w, self.h);
        Some((((self.arrow.x + self.arrow.hot.0 - x as i32) as f32 / w as f32).clamp(0.0, 1.0), ((self.arrow.y + self.arrow.hot.1 - y as i32) as f32 / h as f32).clamp(0.0, 1.0)))
    }
    unsafe fn take(&mut self, s: &SpaBuffer, good: bool) -> Result<(), String> {
        unsafe {
            let d = &*s.datas;
            let arrow = self.plan.pointer.then_some(&self.arrow);
            let raw = if self.card && self.eye.is_some() {
                let e = self.eye.as_mut().unwrap();
                if good {
                    let planes: Vec<gl::Plane> = (0..s.datas_n as usize).map(|i| { let d = &*s.datas.add(i); gl::Plane { fd: d.fd as i32, offset: (*d.chunk).offset, stride: (*d.chunk).stride as u32 } }).collect();
                    e.look(self.w, self.h, FORMS[self.form].1, self.layout, &planes, self.plan.crop)?;
                }
                e.draw(arrow, self.plan.crop, self.w, self.h)?
            } else if good {
                let c = &*d.chunk;
                if d.data.is_null() { return Err("a picture without memory".into()); }
                let from = (c.offset % d.size.max(1)) as usize;
                let stride = if c.stride > 0 { c.stride as usize } else { self.w * 4 };
                let data = std::slice::from_raw_parts(d.data.add(from), (c.size as usize).min(d.size as usize - from));
                let bare = self.mill.as_mut().unwrap().turn(Pixels { data, stride, w: self.w, h: self.h, red: FORMS[self.form].2 }, None)?;
                self.bare = Some(Arc::new(bare));
                self.paint()?
            } else if self.bare.is_some() { self.paint()? } else { return Ok(()) };
            let raw = Arc::new(raw);
            self.last = Some(raw.clone());
            self.last_at = Instant::now();
            self.sink.shot(Shot { raw, at: Instant::now(), pointer: self.spot() });
            Ok(())
        }
    }
    /// The pointer on a copy of the picture without it, for the pointer moves more often than the picture.
    fn paint(&self) -> Result<Raw, String> {
        let bare = self.bare.as_ref().unwrap();
        if !self.plan.pointer || !self.arrow.on || self.arrow.w == 0 { return Ok(bare.again()); }
        let mut r = bare.again().own().map_err(|e| e.0)?;
        self.mill.as_ref().unwrap().arrow(&mut r, &self.arrow, self.w, self.h);
        Ok(r)
    }
    /// Reads where the pointer is, and its picture when it has changed. Says whether there was anything.
    unsafe fn pointer(&mut self, s: &SpaBuffer) -> bool {
        unsafe {
            for i in 0..s.metas_n as usize {
                let m = &*s.metas.add(i);
                if m.kind != 5 || (m.size as usize) < size_of::<Cursor>() { continue; }
                let c = &*(m.data as *const Cursor);
                if c.id == 0 { let was = self.arrow.on; self.arrow.on = false; return was; }
                self.arrow.on = true;
                self.arrow.hot = (c.hot_x, c.hot_y);
                (self.arrow.x, self.arrow.y) = (c.x - c.hot_x, c.y - c.hot_y);
                if c.bitmap as usize >= size_of::<Cursor>() && (c.bitmap + 20) <= m.size {
                    let b = &*((m.data as *const u8).add(c.bitmap as usize) as *const Bitmap);
                    let (w, h, st) = (b.w as usize, b.h as usize, b.stride as usize);
                    if b.format != 0 && w > 0 && h > 0 && w <= 512 && h <= 512 && (c.bitmap + b.offset) as usize + st * h <= m.size as usize {
                        let p = std::slice::from_raw_parts((b as *const Bitmap as *const u8).add(b.offset as usize), st * h);
                        let red = matches!(b.format, 11 | 7);
                        self.arrow.rgba = (0..h).flat_map(|y| (0..w).flat_map(move |x| { let q = &p[y * st + x * 4..][..4]; if red { [q[0], q[1], q[2], q[3]] } else { [q[2], q[1], q[0], q[3]] } })).collect();
                        (self.arrow.w, self.arrow.h) = (w, h);
                    } else if b.w == 0 || b.h == 0 { self.arrow.w = 0; }
                }
                return true;
            }
            false
        }
    }
}
unsafe extern "C" fn changed(d: P, _: c_int, now: c_int, e: *const c_char) {
    unsafe {
        let i = &mut *(d as *mut Inner);
        if now == -1 { i.sink.gone(if e.is_null() { "The desktop ended it".into() } else { CStr::from_ptr(e).to_string_lossy().into() }); }
        else if now == 0 && i.told { i.sink.gone("The desktop ended it".into()); }
    }
}
unsafe extern "C" fn param(d: P, id: u32, p: *const c_void) { unsafe { if id == 4 && !p.is_null() { (*(d as *mut Inner)).agreed(p); } } }
unsafe extern "C" fn process(d: P) { unsafe { (*(d as *mut Inner)).frame(); } }

struct Feed { lib: &'static Lib, main: P, context: P, core: P, inner: *mut Inner, hook: *mut Hook, _events: Box<Events> }
unsafe impl Send for Feed {}
impl Drop for Feed {
    fn drop(&mut self) {
        unsafe {
            let l = self.lib;
            (l.pw_thread_loop_lock)(self.main);
            (l.pw_stream_destroy)((*self.inner).stream);
            (l.pw_core_disconnect)(self.core);
            (l.pw_thread_loop_unlock)(self.main);
            (l.pw_thread_loop_stop)(self.main);
            (l.pw_context_destroy)(self.context);
            (l.pw_thread_loop_destroy)(self.main);
            drop(Box::from_raw(self.inner));
            drop(Box::from_raw(self.hook));
        }
    }
}
/// `fd`: the door that the desktop opened; none for the computer's own.
pub fn start(fd: Option<OwnedFd>, node: u32, plan: Plan, sink: Arc<dyn Sink>) -> Result<Running, String> {
    let l = lib()?;
    unsafe {
        let main = (l.pw_thread_loop_new)(c"outtake".as_ptr(), null_mut());
        let context = (l.pw_context_new)((l.pw_thread_loop_get_loop)(main), null_mut(), 0);
        if main.is_null() || context.is_null() { return Err("PipeWire did not start".into()); }
        if (l.pw_thread_loop_start)(main) < 0 { return Err("PipeWire did not start".into()); }
        (l.pw_thread_loop_lock)(main);
        let core = match fd { Some(f) => (l.pw_context_connect_fd)(context, f.into_raw_fd(), null_mut(), 0), None => (l.pw_context_connect)(context, null_mut(), 0) };
        if core.is_null() { (l.pw_thread_loop_unlock)(main); return Err("PipeWire doesn't answer".into()); }
        let stream = (l.pw_stream_new)(core, c"Outtake".as_ptr(), (l.pw_properties_new_string)(c"media.type=Video media.category=Capture media.role=Screen".as_ptr()));
        // Pictures can stay on the card when the one that draws the desktop is also at hand here.
        let (eye, mods) = if std::env::var_os("OUTTAKE_NO_CARD").is_some() { (None, vec![]) } else { match gl::Eye::new() { Ok(e) => { let m: Vec<Vec<u64>> = FORMS.iter().map(|f| e.layouts(f.1)).collect(); (Some(e), m) } Err(e) => { log(&format!("the card's own memory can't be used: {e}")); (None, vec![]) } } };
        let inner = Box::into_raw(Box::new(Inner { lib: l, stream, sink, plan, eye, mods, form: 0, w: 0, h: 0, card: false, layout: 0, told: false, arrow: Arrow::default(), mill: None, last: None, bare: None, tries: 0, last_at: Instant::now() }));
        let events = Box::new(Events { version: 2, destroy: null_mut(), state_changed: Some(changed), control_info: null_mut(), io_changed: null_mut(), param_changed: Some(param), add_buffer: null_mut(), remove_buffer: null_mut(), process: Some(process), drained: null_mut(), command: null_mut(), trigger_done: null_mut() });
        let hook = Box::into_raw(Box::new(Hook { next: null_mut(), prev: null_mut(), funcs: null(), data: null_mut(), removed: null_mut(), private: null_mut() }));
        (l.pw_stream_add_listener)(stream, hook, &*events, inner.cast());
        let v = (*inner).offers();
        let list: Vec<*const c_void> = v.iter().map(|p| p.as_ptr().cast()).collect();
        // In: find the way yourself, and map plain memory.
        let r = (l.pw_stream_connect)(stream, 0, node, 1 | 4, list.as_ptr(), list.len() as u32);
        (l.pw_thread_loop_unlock)(main);
        let f = Feed { lib: l, main, context, core, inner, hook, _events: events };
        if r < 0 { return Err(format!("PipeWire gives no pictures ({r})")); }
        Ok(Running(Box::new(f)))
    }
}
