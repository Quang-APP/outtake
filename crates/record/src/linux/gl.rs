//! Takes in pictures that lie in the card's own memory, turns their colours on the card, and hands them to an NVIDIA
//! encoder without ever leaving it. On other cards they come down to memory as finished, much smaller NV12.
use crate::{cpu::{Arrow, Mill}, run::log, *};
use outtake_ff::{Card, CudaParts, Pool, sys};
use std::{ffi::{CStr, CString, c_char, c_int, c_uint, c_void}, ptr::{null, null_mut}, thread::ThreadId};

type P = *mut c_void;
pub const fn fourcc(s: &[u8; 4]) -> u32 { u32::from_le_bytes(*s) }
pub struct Plane { pub fd: i32, pub offset: u32, pub stride: u32 }
/// "No particular layout": the driver knows by itself.
const ANY: u64 = 0x00ff_ffff_ffff_ffff;

macro_rules! calls { ($name:ident { $($n:ident: fn($($a:ty),*) $(-> $r:ty)?;)* }) => {
    #[allow(non_snake_case)]
    struct $name { $($n: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
    impl $name {
        #[allow(non_snake_case)]
        fn load(find: &dyn Fn(&CStr) -> P) -> Result<$name, String> { unsafe { $(let p = find(CStr::from_bytes_with_nul(concat!(stringify!($n), "\0").as_bytes()).unwrap()); if p.is_null() { return Err(concat!(stringify!($n), " is missing").into()); } let $n = std::mem::transmute::<P, unsafe extern "C" fn($($a),*) $(-> $r)?>(p);)* Ok($name { $($n,)* }) } }
    }
} }
calls! { Egl {
    eglGetProcAddress: fn(*const c_char) -> P;
    eglInitialize: fn(P, *mut c_int, *mut c_int) -> c_uint;
    eglTerminate: fn(P) -> c_uint;
    eglBindAPI: fn(c_uint) -> c_uint;
    eglChooseConfig: fn(P, *const c_int, *mut P, c_int, *mut c_int) -> c_uint;
    eglCreateContext: fn(P, P, P, *const c_int) -> P;
    eglDestroyContext: fn(P, P) -> c_uint;
    eglMakeCurrent: fn(P, P, P, P) -> c_uint;
    eglGetError: fn() -> c_int;
    eglQueryString: fn(P, c_int) -> *const c_char;
} }
calls! { More {
    eglGetPlatformDisplayEXT: fn(c_uint, P, *const c_int) -> P;
    eglCreateImageKHR: fn(P, P, c_uint, P, *const c_int) -> P;
    eglDestroyImageKHR: fn(P, P) -> c_uint;
    eglQueryDmaBufModifiersEXT: fn(P, c_int, c_int, *mut u64, *mut c_uint, *mut c_int) -> c_uint;
} }
calls! { Gl {
    glGetString: fn(c_uint) -> *const c_char; glGetError: fn() -> c_uint; glFinish: fn(); glFlush: fn();
    glGenTextures: fn(c_int, *mut c_uint); glDeleteTextures: fn(c_int, *const c_uint); glBindTexture: fn(c_uint, c_uint); glActiveTexture: fn(c_uint); glTexParameteri: fn(c_uint, c_uint, c_int);
    glTexStorage2D: fn(c_uint, c_int, c_uint, c_int, c_int); glTexImage2D: fn(c_uint, c_int, c_int, c_int, c_int, c_int, c_uint, c_uint, *const c_void);
    glGenFramebuffers: fn(c_int, *mut c_uint); glBindFramebuffer: fn(c_uint, c_uint); glFramebufferTexture2D: fn(c_uint, c_uint, c_uint, c_uint, c_int); glCheckFramebufferStatus: fn(c_uint) -> c_uint;
    glViewport: fn(c_int, c_int, c_int, c_int); glClearColor: fn(f32, f32, f32, f32); glClear: fn(c_uint); glDisable: fn(c_uint);
    glCreateShader: fn(c_uint) -> c_uint; glShaderSource: fn(c_uint, c_int, *const *const c_char, *const c_int); glCompileShader: fn(c_uint); glGetShaderiv: fn(c_uint, c_uint, *mut c_int); glGetShaderInfoLog: fn(c_uint, c_int, *mut c_int, *mut c_char);
    glCreateProgram: fn() -> c_uint; glAttachShader: fn(c_uint, c_uint); glLinkProgram: fn(c_uint); glGetProgramiv: fn(c_uint, c_uint, *mut c_int); glUseProgram: fn(c_uint); glGetUniformLocation: fn(c_uint, *const c_char) -> c_int;
    glUniform1i: fn(c_int, c_int); glUniform4f: fn(c_int, f32, f32, f32, f32); glDrawArrays: fn(c_uint, c_int, c_int);
    glGenVertexArrays: fn(c_int, *mut c_uint); glBindVertexArray: fn(c_uint); glReadPixels: fn(c_int, c_int, c_int, c_int, c_uint, c_uint, *mut c_void); glPixelStorei: fn(c_uint, c_int);
    glEGLImageTargetTexture2DOES: fn(c_uint, P);
} }
#[repr(C)]
#[derive(Default)]
struct Copy2D { sx: usize, sy: usize, src_kind: c_uint, src_host: usize, src_dev: usize, src_array: usize, src_pitch: usize, dx: usize, dy: usize, dst_kind: c_uint, dst_host: usize, dst_dev: usize, dst_array: usize, dst_pitch: usize, wide: usize, high: usize }
calls! { Cuda {
    cuCtxPushCurrent_v2: fn(P) -> c_int; cuCtxPopCurrent_v2: fn(*mut P) -> c_int;
    cuGraphicsGLRegisterImage: fn(*mut P, c_uint, c_uint, c_uint) -> c_int; cuGraphicsUnregisterResource: fn(P) -> c_int;
    cuGraphicsMapResources: fn(c_uint, *mut P, P) -> c_int; cuGraphicsUnmapResources: fn(c_uint, *mut P, P) -> c_int;
    cuGraphicsSubResourceGetMappedArray: fn(*mut usize, P, c_uint, c_uint) -> c_int; cuMemcpy2D_v2: fn(*const Copy2D) -> c_int;
} }

const T2: c_uint = 0x0DE1;
const EXTERNAL: c_uint = 0x8D65;
const VERTEX: &str = "#version 300 es\nout vec2 p; void main() { p = vec2(float(gl_VertexID & 1) * 2.0, float(gl_VertexID >> 1) * 2.0); gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0); }";
const COPY: &str = "#version 300 es\n#extension GL_OES_EGL_image_external_essl3 : require\nprecision highp float; in vec2 p; out vec4 o; uniform samplerExternalOES t; uniform vec4 part; void main() { o = vec4(texture(t, part.xy + p * part.zw).rgb, 1.0); }";
/// Reads the picture with the pointer on it. `r`: where the pointer is, in parts of the picture.
const HEAD: &str = "#version 300 es\nprecision highp float; in vec2 p; uniform sampler2D t; uniform sampler2D c; uniform vec4 r; uniform vec4 size;
vec3 see(vec2 q) { vec3 v = texture(t, q).rgb; vec2 u = (q - r.xy) / r.zw; if (r.z > 0.0 && u.x >= 0.0 && u.y >= 0.0 && u.x <= 1.0 && u.y <= 1.0) { vec4 k = texture(c, u); v = v * (1.0 - k.a) + k.rgb; } return v; }
float luma(vec3 v) { return dot(v, vec3(0.18259, 0.61423, 0.06201)) + 0.062745; }
vec2 hues(vec3 v) { return vec2(dot(v, vec3(-0.10064, -0.33857, 0.43922)), dot(v, vec3(0.43922, -0.39894, -0.04027))) + 0.501961; }\n";
const LUMA: &str = "out float o; void main() { o = luma(see(p)); }";
const HUES: &str = "out vec2 o; void main() { o = hues(see(p)); }";
/// Both planes in one picture of four bytes a dot, which every card can read back.
const PACK: &str = "out vec4 o; void main() { ivec2 d = ivec2(gl_FragCoord.xy); vec2 s = size.xy; int h = int(s.y);
if (d.y < h) { float x = float(d.x * 4); float y = float(d.y) + 0.5; o = vec4(luma(see(vec2(x + 0.5, y) / s)), luma(see(vec2(x + 1.5, y) / s)), luma(see(vec2(x + 2.5, y) / s)), luma(see(vec2(x + 3.5, y) / s))); }
else { float x = float(d.x * 4); float y = float((d.y - h) * 2) + 1.0; o = vec4(hues(see(vec2(x + 1.0, y) / s)), hues(see(vec2(x + 3.0, y) / s))); } }";

struct Way { cuda: Cuda, context: P, stream: P, planes: [P; 2], pool: Arc<Pool>, _l: libloading::Library }
struct Made { w: usize, h: usize, base: [c_uint; 2], arrow: c_uint, luma: [c_uint; 2], hues: [c_uint; 2], pack: [c_uint; 2], way: Option<Way>, looked: bool, shape: (usize, usize, usize) }
/// Eyes on the card that draws the desktop.
pub struct Eye { egl: Egl, more: More, gl: Gl, dpy: P, ctx: P, wayland: P, on: Option<ThreadId>, vao: c_uint, copy: c_uint, plain: [c_uint; 3], made: Option<Made>, _libs: Vec<libloading::Library> }
unsafe impl Send for Eye {}
impl Eye {
    pub fn new() -> Result<Eye, String> {
        unsafe {
            let l = libloading::Library::new("libEGL.so.1").map_err(|e| e.to_string())?;
            let sym = |n: &CStr| l.get::<*mut c_void>(n.to_bytes_with_nul()).map_or(null_mut(), |s| *s);
            let egl = Egl::load(&sym)?;
            let get = |n: &CStr| (egl.eglGetProcAddress)(n.as_ptr());
            let more = More::load(&get)?;
            let mut libs = vec![];
            // Asked through the desktop's own connection, the answer is the card that the desktop runs on.
            let mut wayland = null_mut();
            let mut dpy = null_mut();
            if std::env::var_os("WAYLAND_DISPLAY").is_some() && let Ok(w) = libloading::Library::new("libwayland-client.so.0") {
                if let Ok(f) = w.get::<unsafe extern "C" fn(*const c_char) -> P>(b"wl_display_connect\0") { wayland = f(null()); }
                if !wayland.is_null() { dpy = (more.eglGetPlatformDisplayEXT)(0x31D8, wayland, null()); }
                libs.push(w);
            }
            if dpy.is_null() { dpy = (more.eglGetPlatformDisplayEXT)(0x31DD, null_mut(), null()); }
            if dpy.is_null() || (egl.eglInitialize)(dpy, null_mut(), null_mut()) == 0 { return Err("no display on the card".into()); }
            let ext = CStr::from_ptr((egl.eglQueryString)(dpy, 0x3055)).to_string_lossy().to_string();
            for e in ["EGL_EXT_image_dma_buf_import_modifiers", "EGL_KHR_surfaceless_context"] { if !ext.contains(e) { return Err(format!("{e} is missing")); } }
            (egl.eglBindAPI)(0x30A0);
            let mut cfg = null_mut();
            let mut n = 0;
            (egl.eglChooseConfig)(dpy, [0x3040, 0x40, 0x3033, 0, 0x3038].as_ptr(), &mut cfg, 1, &mut n);
            let ctx = (egl.eglCreateContext)(dpy, cfg, null_mut(), [0x3098, 3, 0x3038].as_ptr());
            if ctx.is_null() { return Err(format!("no context ({:#x})", (egl.eglGetError)())); }
            let gles = libloading::Library::new("libGLESv2.so.2").ok();
            let find = |n: &CStr| { let p = get(n); if p.is_null() { gles.as_ref().and_then(|l| l.get::<*mut c_void>(n.to_bytes_with_nul()).ok().map(|s| *s)).unwrap_or(null_mut()) } else { p } };
            let gl = Gl::load(&find)?;
            libs.extend(gles);
            libs.push(l);
            let mut e = Eye { egl, more, gl, dpy, ctx, wayland, on: None, vao: 0, copy: 0, plain: [0; 3], made: None, _libs: libs };
            e.enter()?;
            let card = CStr::from_ptr((e.gl.glGetString)(0x1F01)).to_string_lossy().to_string();
            log(&format!("the desktop is drawn by {card}"));
            (e.gl.glGenVertexArrays)(1, &mut e.vao);
            e.copy = e.program(COPY)?;
            for (i, s) in [LUMA, HUES, PACK].iter().enumerate() { e.plain[i] = e.program(&format!("{HEAD}{s}"))?; }
            e.leave();
            Ok(e)
        }
    }
    unsafe fn enter(&mut self) -> Result<(), String> {
        let me = std::thread::current().id();
        if self.on == Some(me) { return Ok(()); }
        if unsafe { (self.egl.eglMakeCurrent)(self.dpy, null_mut(), null_mut(), self.ctx) } == 0 { return Err("the card is taken".into()); }
        self.on = Some(me);
        Ok(())
    }
    unsafe fn leave(&mut self) { unsafe { (self.egl.eglMakeCurrent)(self.dpy, null_mut(), null_mut(), null_mut()); } self.on = None; }
    unsafe fn program(&self, f: &str) -> Result<c_uint, String> {
        unsafe {
            let g = &self.gl;
            let p = (g.glCreateProgram)();
            for (k, s) in [(0x8B31, VERTEX), (0x8B30, f)] {
                let x = (g.glCreateShader)(k);
                let c = CString::new(s).unwrap();
                (g.glShaderSource)(x, 1, &c.as_ptr(), null());
                (g.glCompileShader)(x);
                let mut ok = 0;
                (g.glGetShaderiv)(x, 0x8B81, &mut ok);
                if ok == 0 { let mut b = [0 as c_char; 512]; (g.glGetShaderInfoLog)(x, 512, null_mut(), b.as_mut_ptr()); return Err(CStr::from_ptr(b.as_ptr()).to_string_lossy().into()); }
                (g.glAttachShader)(p, x);
            }
            (g.glLinkProgram)(p);
            let mut ok = 0;
            (g.glGetProgramiv)(p, 0x8B82, &mut ok);
            if ok == 0 { return Err("the program doesn't fit together".into()); }
            Ok(p)
        }
    }
    /// The layouts in which this card can take in dots of this kind.
    pub fn layouts(&self, form: u32) -> Vec<u64> {
        unsafe {
            let mut n = 0;
            if (self.more.eglQueryDmaBufModifiersEXT)(self.dpy, form as c_int, 0, null_mut(), null_mut(), &mut n) == 0 || n <= 0 { return vec![]; }
            let (mut v, mut only) = (vec![0u64; n as usize], vec![0; n as usize]);
            (self.more.eglQueryDmaBufModifiersEXT)(self.dpy, form as c_int, n, v.as_mut_ptr(), only.as_mut_ptr(), &mut n);
            v.truncate(n.max(0) as usize);
            if !v.is_empty() && !v.contains(&ANY) { v.push(ANY); }
            v
        }
    }
    unsafe fn canvas(&self, form: c_uint, w: usize, h: usize) -> Result<[c_uint; 2], String> {
        unsafe {
            let g = &self.gl;
            let (mut t, mut f) = (0, 0);
            (g.glGenTextures)(1, &mut t);
            (g.glBindTexture)(T2, t);
            (g.glTexStorage2D)(T2, 1, form, w as c_int, h as c_int);
            for (k, v) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] { (g.glTexParameteri)(T2, k, v); }
            (g.glGenFramebuffers)(1, &mut f);
            (g.glBindFramebuffer)(0x8D40, f);
            (g.glFramebufferTexture2D)(0x8D40, 0x8CE0, T2, t, 0);
            if (g.glCheckFramebufferStatus)(0x8D40) != 0x8CD5 { return Err("the card can't paint on this".into()); }
            Ok([t, f])
        }
    }
    /// Sets up for a film of this size. Gives the pool from which an encoder on the card can take its pictures, if that works.
    pub fn size(&mut self, w: usize, h: usize, card: Option<Card>) -> Result<(Option<Arc<Pool>>, String), String> {
        unsafe {
            self.enter()?;
            let mut arrow = 0;
            (self.gl.glGenTextures)(1, &mut arrow);
            let mut m = Made { w, h, base: self.canvas(0x8058, w, h)?, arrow, luma: [0; 2], hues: [0; 2], pack: [0; 2], way: None, looked: false, shape: (0, 0, 0) };
            let mut why = String::new();
            if card == Some(Card::Cuda) {
                m.luma = self.canvas(0x8229, w, h)?;
                m.hues = self.canvas(0x822B, w / 2, h / 2)?;
                match cuda(&m) { Ok(c) => m.way = Some(c), Err(e) => why = e }
            }
            if m.way.is_none() { m.pack = self.canvas(0x8058, w.div_ceil(4), h * 3 / 2)?; }
            let r = match &m.way { Some(c) => (Some(c.pool.clone()), "straight from the card to its encoder".to_string()), None => { if !why.is_empty() { log(&format!("not straight to the encoder: {why}")); } (None, "turned on the card, then through memory".into()) } };
            self.made = Some(m);
            Ok(r)
        }
    }
    /// Takes in a new picture of the desktop.
    pub fn look(&mut self, w: usize, h: usize, form: u32, layout: u64, planes: &[Plane], crop: Option<[u32; 4]>) -> Result<(), String> {
        unsafe {
            self.enter()?;
            let mut a: Vec<c_int> = vec![0x3057, w as c_int, 0x3056, h as c_int, 0x3271, form as c_int];
            const KEYS: [[c_int; 5]; 4] = [[0x3272, 0x3273, 0x3274, 0x3443, 0x3444], [0x3275, 0x3276, 0x3277, 0x3445, 0x3446], [0x3278, 0x3279, 0x327A, 0x3447, 0x3448], [0x3440, 0x3441, 0x3442, 0x3449, 0x344A]];
            for (k, p) in KEYS.iter().zip(planes) { a.extend([k[0], p.fd, k[1], p.offset as c_int, k[2], p.stride as c_int]); if layout != ANY { a.extend([k[3], layout as u32 as c_int, k[4], (layout >> 32) as u32 as c_int]); } }
            a.push(0x3038);
            let image = (self.more.eglCreateImageKHR)(self.dpy, null_mut(), 0x3270, null_mut(), a.as_ptr());
            if image.is_null() { return Err(format!("the card can't read this picture ({:#x}, layout {layout:#x})", (self.egl.eglGetError)())); }
            let g = &self.gl;
            let m = self.made.as_mut().unwrap();
            let mut t = 0;
            (g.glGenTextures)(1, &mut t);
            (g.glActiveTexture)(0x84C0);
            (g.glBindTexture)(EXTERNAL, t);
            for (k, v) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] { (g.glTexParameteri)(EXTERNAL, k, v); }
            (g.glEGLImageTargetTexture2DOES)(EXTERNAL, image);
            let [x, y, cw, ch] = Mill::part(crop, w, h);
            let k = (m.w as f64 / cw as f64).min(m.h as f64 / ch as f64);
            let same = cw.abs_diff(m.w) < 2 && ch.abs_diff(m.h) < 2;
            let (fw, fh) = if same { (m.w, m.h) } else { ((cw as f64 * k).round() as usize, (ch as f64 * k).round() as usize) };
            (g.glBindFramebuffer)(0x8D40, m.base[1]);
            (g.glViewport)(0, 0, m.w as c_int, m.h as c_int);
            if (fw, fh) != (m.w, m.h) { (g.glClearColor)(0.0, 0.0, 0.0, 1.0); (g.glClear)(0x4000); }
            (g.glViewport)(((m.w - fw.min(m.w)) / 2) as c_int, ((m.h - fh.min(m.h)) / 2) as c_int, fw as c_int, fh as c_int);
            (g.glUseProgram)(self.copy);
            (g.glUniform1i)((g.glGetUniformLocation)(self.copy, c"t".as_ptr()), 0);
            (g.glUniform4f)((g.glGetUniformLocation)(self.copy, c"part".as_ptr()), x as f32 / w as f32, y as f32 / h as f32, cw as f32 / w as f32, ch as f32 / h as f32);
            (g.glBindVertexArray)(self.vao);
            (g.glDrawArrays)(5, 0, 3);
            (g.glBindTexture)(EXTERNAL, 0);
            (g.glDeleteTextures)(1, &t);
            (self.more.eglDestroyImageKHR)(self.dpy, image);
            m.looked = true;
            // The desktop gets its picture back when this returns, so it must have been read by then.
            let e = (g.glGetError)();
            if e != 0 { return Err(format!("the card stumbled ({e:#x})")); }
            (g.glFinish)();
            Ok(())
        }
    }
    /// The last picture with the pointer on it, in the colours of video.
    pub fn draw(&mut self, arrow: Option<&Arrow>, crop: Option<[u32; 4]>, w: usize, h: usize) -> Result<Raw, String> {
        unsafe {
            self.enter()?;
            let g = &self.gl;
            let m = self.made.as_mut().unwrap();
            if !m.looked { return Err("nothing to draw yet".into()); }
            let mut r = [0f32; 4];
            if let Some(a) = arrow && a.on && a.w > 0 && a.rgba.len() >= a.w * a.h * 4 {
                let shape = (a.w, a.h, a.rgba.iter().step_by(37).fold(a.rgba.len(), |s, b| s.wrapping_mul(31).wrapping_add(*b as usize)));
                (g.glActiveTexture)(0x84C1);
                (g.glBindTexture)(T2, m.arrow);
                if shape != m.shape { m.shape = shape; (g.glPixelStorei)(0x0CF5, 4); (g.glTexImage2D)(T2, 0, 0x8058, a.w as c_int, a.h as c_int, 0, 0x1908, 0x1401, a.rgba.as_ptr().cast()); for (k, v) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] { (g.glTexParameteri)(T2, k, v); } }
                let [x, y, cw, ch] = Mill::part(crop, w, h);
                let k = (m.w as f64 / cw as f64).min(m.h as f64 / ch as f64);
                let (ox, oy) = ((m.w as f64 - cw as f64 * k) / 2.0, (m.h as f64 - ch as f64 * k) / 2.0);
                r = [((a.x as f64 - x as f64) * k + ox) / m.w as f64, ((a.y as f64 - y as f64) * k + oy) / m.h as f64, a.w as f64 * k / m.w as f64, a.h as f64 * k / m.h as f64].map(|v| v as f32);
            }
            (g.glActiveTexture)(0x84C0);
            (g.glBindTexture)(T2, m.base[0]);
            (g.glBindVertexArray)(self.vao);
            let pass = |p: c_uint, on: c_uint, pw: usize, ph: usize| {
                (g.glBindFramebuffer)(0x8D40, on);
                (g.glViewport)(0, 0, pw as c_int, ph as c_int);
                (g.glUseProgram)(p);
                let u = |n: &CStr| (g.glGetUniformLocation)(p, n.as_ptr());
                (g.glUniform1i)(u(c"t"), 0);
                (g.glUniform1i)(u(c"c"), 1);
                (g.glUniform4f)(u(c"r"), r[0], r[1], r[2], r[3]);
                (g.glUniform4f)(u(c"size"), m.w as f32, m.h as f32, 0.0, 0.0);
                (g.glDrawArrays)(5, 0, 3);
            };
            if let Some(c) = &m.way {
                pass(self.plain[0], m.luma[1], m.w, m.h);
                pass(self.plain[1], m.hues[1], m.w / 2, m.h / 2);
                (g.glFlush)();
                return c.take(m.w, m.h);
            }
            let (pw, ph) = (m.w.div_ceil(4), m.h * 3 / 2);
            pass(self.plain[2], m.pack[1], pw, ph);
            let mut raw = Raw::picture(sys::AV_PIX_FMT_NV12 as i32, m.w, m.h).map_err(|e| e.0)?;
            let (ys, cs) = (raw.stride(0), raw.stride(1));
            (g.glPixelStorei)(0x0D05, 4);
            let whole = |s: usize| s.is_multiple_of(4) && s / 4 >= pw;
            if whole(ys) && whole(cs) {
                // Rows go right to their places.
                (g.glPixelStorei)(0x0D02, (ys / 4) as c_int);
                (g.glReadPixels)(0, 0, pw as c_int, m.h as c_int, 0x1908, 0x1401, raw.plane_mut(0, m.h).as_mut_ptr().cast());
                (g.glPixelStorei)(0x0D02, (cs / 4) as c_int);
                (g.glReadPixels)(0, m.h as c_int, pw as c_int, (m.h / 2) as c_int, 0x1908, 0x1401, raw.plane_mut(1, m.h / 2).as_mut_ptr().cast());
                (g.glPixelStorei)(0x0D02, 0);
            } else { return Err("an odd width".into()); }
            let e = (g.glGetError)();
            if e != 0 { return Err(format!("the card stumbled ({e:#x})")); }
            Ok(raw)
        }
    }
}
impl Drop for Eye {
    fn drop(&mut self) {
        unsafe {
            if self.enter().is_ok() { if let Some(Made { way: Some(c), .. }) = &mut self.made { c.close(); } self.leave(); }
            (self.egl.eglDestroyContext)(self.dpy, self.ctx);
            (self.egl.eglTerminate)(self.dpy);
            if !self.wayland.is_null() && let Ok(l) = libloading::Library::new("libwayland-client.so.0") && let Ok(f) = l.get::<unsafe extern "C" fn(P)>(b"wl_display_disconnect\0") { f(self.wayland); }
        }
    }
}
/// Makes the two planes known to CUDA. Fails when the desktop runs on another card than the encoder.
fn cuda(m: &Made) -> Result<Way, String> {
    unsafe {
        let dev = outtake_ff::card(Card::Cuda).map_err(|e| e.0)?;
        let parts: &CudaParts = dev.parts();
        let l = libloading::Library::new("libcuda.so.1").map_err(|e| e.to_string())?;
        let c = Cuda::load(&|n| l.get::<*mut c_void>(n.to_bytes_with_nul()).map_or(null_mut(), |s| *s))?;
        if (c.cuCtxPushCurrent_v2)(parts.context) != 0 { return Err("CUDA is busy".into()); }
        let mut planes = [null_mut(); 2];
        let mut e = 0;
        // Only read, never written, from there.
        for (p, t) in planes.iter_mut().zip([m.luma[0], m.hues[0]]) { if e == 0 { e = (c.cuGraphicsGLRegisterImage)(p, t, T2, 1); } }
        (c.cuCtxPopCurrent_v2)(&mut null_mut());
        if e != 0 { return Err(format!("the desktop runs on another card (CUDA {e})")); }
        let pool = Arc::new(Pool::new(dev, Card::Cuda, m.w, m.h, 0).map_err(|e| e.0)?);
        let w = Way { cuda: c, context: parts.context, stream: parts.stream, planes, pool, _l: l };
        w.take(m.w, m.h)?;
        Ok(w)
    }
}
impl Way {
    unsafe fn take(&self, w: usize, h: usize) -> Result<Raw, String> {
        unsafe {
            let c = &self.cuda;
            let raw = self.pool.take().map_err(|e| e.0)?;
            let f = &*raw.ptr();
            let mut p = self.planes;
            if (c.cuCtxPushCurrent_v2)(self.context) != 0 { return Err("CUDA is busy".into()); }
            let mut e = (c.cuGraphicsMapResources)(2, p.as_mut_ptr(), self.stream);
            if e == 0 {
                for i in 0..2 {
                    let mut a = 0;
                    if e == 0 { e = (c.cuGraphicsSubResourceGetMappedArray)(&mut a, p[i], 0, 0); }
                    let d = Copy2D { src_kind: 3, src_array: a, dst_kind: 2, dst_dev: f.data[i] as usize, dst_pitch: f.linesize[i] as usize, wide: w, high: if i == 0 { h } else { h / 2 }, ..Default::default() };
                    if e == 0 { e = (c.cuMemcpy2D_v2)(&d); }
                }
                (c.cuGraphicsUnmapResources)(2, p.as_mut_ptr(), self.stream);
            }
            (c.cuCtxPopCurrent_v2)(&mut null_mut());
            if e == 0 { Ok(raw) } else { Err(format!("the way to the encoder is blocked (CUDA {e})")) }
        }
    }
    unsafe fn close(&mut self) { unsafe { (self.cuda.cuCtxPushCurrent_v2)(self.context); for p in self.planes { (self.cuda.cuGraphicsUnregisterResource)(p); } (self.cuda.cuCtxPopCurrent_v2)(&mut null_mut()); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Needs EGL, but no particular card.
    #[test]
    fn colours_come_out_like_those_from_memory() {
        let Ok(mut e) = Eye::new() else { return };
        let (w, h) = (320, 180);
        assert!(e.size(w, h, None).unwrap().0.is_none());
        for (c, want) in [([1.0, 1.0, 1.0], [235u8, 128, 128]), ([1.0, 0.0, 0.0], [63, 102, 240]), ([0.0, 1.0, 0.0], [173, 42, 26]), ([0.0, 0.0, 1.0], [32, 240, 118]), ([0.0, 0.0, 0.0], [16, 128, 128])] {
            unsafe { e.enter().unwrap(); let m = e.made.as_mut().unwrap(); (e.gl.glBindFramebuffer)(0x8D40, m.base[1]); (e.gl.glClearColor)(c[0], c[1], c[2], 1.0); (e.gl.glClear)(0x4000); m.looked = true; }
            let mut r = e.draw(None, None, w, h).unwrap();
            let (a, b) = (r.stride(0), r.stride(1));
            for (x, y) in [(0, 0), (161, 91), (319, 179)] {
                let l = r.plane_mut(0, h)[y * a + x];
                let u = r.plane_mut(1, h / 2)[y / 2 * b + x / 2 * 2..][..2].to_vec();
                for (g, w) in [l, u[0], u[1]].iter().zip(want) { assert!(g.abs_diff(w) <= 2, "{c:?} {l} {u:?}"); }
            }
        }
        // White pointer on black, right way up.
        let a = Arrow { rgba: vec![255; 16 * 16 * 4], w: 16, h: 16, x: 300, y: 10, hot: (0, 0), on: true };
        let mut r = e.draw(Some(&a), None, w, h).unwrap();
        let s = r.stride(0);
        let p = r.plane_mut(0, h);
        assert!(p[18 * s + 308] > 230 && p[18 * s + 290] < 20 && p[160 * s + 308] < 20);
    }
}
