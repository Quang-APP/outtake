use crate::{probe::Input, *};
use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::Mutex;

// ---- what FFmpeg says while it opens something, so that a refusal can be explained
#[cfg(windows)]
type Args = sys::va_list;
#[cfg(not(windows))]
type Args = *mut sys::__va_list_tag;
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
unsafe extern "C" fn listen(who: *mut c_void, level: c_int, fmt: *const c_char, args: Args) {
    if level > 16 { return; }
    let mut b = [0 as c_char; 512];
    let mut first = 1;
    unsafe { sys::av_log_format_line2(who, level, fmt, args, b.as_mut_ptr(), b.len() as c_int, &mut first); }
    let s = unsafe { CStr::from_ptr(b.as_ptr()) }.to_string_lossy().trim().to_string();
    if std::env::var_os("OUTTAKE_LOG").is_some() { eprintln!("{s}"); }
    if let Ok(mut l) = SAID.lock() { if l.len() > 40 { l.remove(0); } l.push(s); }
}
/// Keeps the last complaints for `said`.
pub fn keep_log() { unsafe { sys::av_log_set_callback(Some(listen)) } }
pub fn said() -> Vec<String> { SAID.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default() }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Codec { H264, Hevc, Av1 }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rate { /// As many bits as it takes to look this good: 0 best, 51 worst.
    Look(u8), /// Bits a second, on average.
    Bits(i64) }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape { pub w: usize, pub h: usize, pub fps: (i32, i32), pub rate: Rate, /// Pictures from one whole picture to the next.
    pub gop: i32, /// While a game runs: quick, and nothing held back.
    pub live: bool }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Maker { pub name: &'static str, pub label: &'static str, pub card: Option<Card> }
/// Every way to write this kind of video that is worth trying, best first. The last one needs no card.
pub fn makers(c: Codec) -> &'static [Maker] {
    const fn m(name: &'static str, label: &'static str, card: Option<Card>) -> Maker { Maker { name, label, card } }
    match (c, cfg!(windows)) {
        (Codec::H264, false) => const { &[m("h264_nvenc", "NVIDIA", Some(Card::Cuda)), m("h264_vulkan", "Vulkan", Some(Card::Vulkan)), m("libopenh264", "Processor", None)] },
        (Codec::Hevc, false) => const { &[m("hevc_nvenc", "NVIDIA", Some(Card::Cuda)), m("hevc_vulkan", "Vulkan", Some(Card::Vulkan))] },
        (Codec::Av1, false) => const { &[m("av1_nvenc", "NVIDIA", Some(Card::Cuda)), m("av1_vulkan", "Vulkan", Some(Card::Vulkan))] },
        (Codec::H264, true) => const { &[m("h264_nvenc", "NVIDIA", Some(Card::D3d11)), m("h264_amf", "AMD", Some(Card::D3d11)), m("h264_mf", "Windows", None), m("libopenh264", "Processor", None)] },
        (Codec::Hevc, true) => const { &[m("hevc_nvenc", "NVIDIA", Some(Card::D3d11)), m("hevc_amf", "AMD", Some(Card::D3d11)), m("hevc_mf", "Windows", None)] },
        (Codec::Av1, true) => const { &[m("av1_nvenc", "NVIDIA", Some(Card::D3d11)), m("av1_amf", "AMD", Some(Card::D3d11))] },
    }
}

/// A piece of finished video or sound. Copies share the same memory.
pub struct Packet(pub(crate) *mut sys::AVPacket);
unsafe impl Send for Packet {}
unsafe impl Sync for Packet {}
impl Packet {
    pub(crate) fn new() -> Packet { Packet(unsafe { sys::av_packet_alloc() }) }
    pub fn key(&self) -> bool { unsafe { (*self.0).flags & sys::AV_PKT_FLAG_KEY as c_int != 0 } }
    pub fn len(&self) -> usize { unsafe { (*self.0).size as usize } }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    /// The loudest place of a packet of plain sound, as outlines keep it.
    pub fn peak(&self) -> u8 { let b = unsafe { std::slice::from_raw_parts((*self.0).data, self.len()) }; let p = b.chunks_exact(2).fold(0u16, |a, x| a.max(i16::from_le_bytes([x[0], x[1]]).unsigned_abs())); ((p as f32 / 32767.0).min(1.0).powf(0.6) * 255.0) as u8 }
    pub fn pts(&self) -> i64 { unsafe { (*self.0).pts } }
    pub fn dts(&self) -> i64 { unsafe { (*self.0).dts } }
    /// Earlier by so much, in the units of its writer.
    pub fn earlier(&self, by: i64) -> Packet { let p = self.clone(); unsafe { (*p.0).pts -= by; (*p.0).dts -= by; } p }
}
impl Clone for Packet { fn clone(&self) -> Packet { Packet(unsafe { sys::av_packet_clone(self.0) }) } }
impl Drop for Packet { fn drop(&mut self) { unsafe { sys::av_packet_free(&mut self.0) } } }

pub(crate) struct Ctx(pub *mut sys::AVCodecContext);
unsafe impl Send for Ctx {}
impl Drop for Ctx { fn drop(&mut self) { unsafe { sys::avcodec_free_context(&mut self.0) } } }
impl Ctx {
    fn set(&self, k: &str, v: &str) { unsafe { if sys::av_opt_set((*self.0).priv_data, c(k).as_ptr(), c(v).as_ptr(), 0) < 0 && std::env::var_os("OUTTAKE_LOG").is_some() { eprintln!("option {k}={v} refused"); } } }
    fn packets(&self) -> Result<Vec<Packet>> {
        let mut v = vec![];
        loop {
            let p = Packet::new();
            let r = unsafe { sys::avcodec_receive_packet(self.0, p.0) };
            if r == AGAIN || r == EOF { return Ok(v); }
            ok(r)?;
            v.push(p);
        }
    }
}

/// Turns pictures into video.
pub struct VideoOut { ctx: Ctx, pub maker: Maker, pub shape: Shape, up: Option<Pool> }
impl VideoOut {
    /// With a pool the pictures stay on the card; without one they come as NV12 from memory.
    pub fn open(maker: Maker, codec: Codec, s: Shape, pool: Option<&Pool>) -> Result<VideoOut> {
        unsafe {
            let enc = sys::avcodec_find_encoder_by_name(c(maker.name).as_ptr());
            if enc.is_null() { return err("not built in"); }
            let ctx = Ctx(sys::avcodec_alloc_context3(enc));
            let x = &mut *ctx.0;
            x.width = s.w as i32;
            x.height = s.h as i32;
            x.time_base = sys::AVRational { num: s.fps.1, den: s.fps.0 };
            x.framerate = sys::AVRational { num: s.fps.0, den: s.fps.1 };
            x.gop_size = s.gop;
            x.flags |= sys::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
            x.color_range = sys::AVCOL_RANGE_MPEG;
            x.colorspace = sys::AVCOL_SPC_BT709;
            x.color_primaries = sys::AVCOL_PRI_BT709;
            x.color_trc = sys::AVCOL_TRC_BT709;
            x.sample_aspect_ratio = sys::AVRational { num: 1, den: 1 };
            x.pix_fmt = sys::AV_PIX_FMT_NV12;
            // What a picture of this size needs to look clean, for writers that only know bits.
            let per = s.w as f64 * s.h as f64 * (s.fps.0 as f64 / s.fps.1 as f64).powf(0.75) * 60f64.powf(0.25);
            let bits = |q: u8| (per * 0.16 * 2f64.powf((20.0 - q as f64) / 6.0)) as i64;
            let mut up = None;
            if maker.name.ends_with("_nvenc") {
                ctx.set("preset", if s.live { "p4" } else { "p5" });
                ctx.set("tune", "hq");
                if codec == Codec::H264 { ctx.set("profile", "high"); }
                ctx.set("rc", "vbr");
                ctx.set("spatial-aq", "1");
                ctx.set("bf", "0");
                if !s.live { x.max_b_frames = 2; ctx.set("temporal-aq", "1"); if codec == Codec::H264 { ctx.set("b_ref_mode", "middle"); } } else { x.max_b_frames = 0; ctx.set("delay", "0"); }
                match s.rate { Rate::Look(q) => { ctx.set("cq", &q.to_string()); x.bit_rate = 0; x.rc_max_rate = bits(q) * 5; x.rc_buffer_size = (x.rc_max_rate * 2).min(i32::MAX as i64) as i32; } Rate::Bits(b) => { x.bit_rate = b; x.rc_max_rate = b * 3 / 2; x.rc_buffer_size = (b * 2).min(i32::MAX as i64) as i32; } }
            } else if maker.name.ends_with("_amf") {
                ctx.set("usage", "transcoding");
                ctx.set("quality", if s.live { "balanced" } else { "quality" });
                match s.rate { Rate::Look(q) => { ctx.set("rc", "cqp"); for k in ["qp_i", "qp_p"] { ctx.set(k, &q.to_string()); } } Rate::Bits(b) => { ctx.set("rc", "vbr_peak"); x.bit_rate = b; x.rc_max_rate = b * 3 / 2; } }
            } else if maker.name.ends_with("_vulkan") {
                x.pix_fmt = sys::AV_PIX_FMT_VULKAN;
                if pool.is_none() { up = Some(Pool::new(card(Card::Vulkan)?, Card::Vulkan, s.w, s.h, 0)?); }
                match s.rate { Rate::Look(q) => { ctx.set("rc_mode", "cqp"); x.global_quality = q as i32; ctx.set("qp", &q.to_string()); } Rate::Bits(b) => { ctx.set("rc_mode", "vbr"); x.bit_rate = b; x.rc_max_rate = b * 3 / 2; } }
                x.max_b_frames = 0;
            } else if maker.name.ends_with("_mf") {
                ctx.set("hw_encoding", "1");
                ctx.set("rate_control", "u_vbr");
                x.bit_rate = match s.rate { Rate::Look(q) => bits(q), Rate::Bits(b) => b };
                x.rc_max_rate = x.bit_rate * 3 / 2;
            } else {
                x.pix_fmt = sys::AV_PIX_FMT_YUV420P;
                ctx.set("allow_skip_frames", "0");
                ctx.set("rc_mode", "quality");
                ctx.set("profile", "high");
                x.bit_rate = match s.rate { Rate::Look(q) => bits(q), Rate::Bits(b) => b };
                x.rc_max_rate = x.bit_rate * 2;
                x.slices = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8) as i32;
                x.thread_count = x.slices;
                if !s.live { x.qmin = 8; x.qmax = 42; }
            }
            if let Some(p) = pool.or(up.as_ref()) { x.pix_fmt = maker.card.unwrap().pixels() as _; x.hw_frames_ctx = p.ctx.again(); }
            said();
            ok(sys::avcodec_open2(ctx.0, enc, null_mut())).map_err(|e| Error(said().last().cloned().unwrap_or(e.0)))?;
            Ok(VideoOut { ctx, maker, shape: s, up })
        }
    }
    /// The best one that really works here, and why the ones before it didn't.
    pub fn best(codec: Codec, s: Shape) -> Result<(VideoOut, Vec<(Maker, String)>)> {
        let mut no = vec![];
        for &m in makers(codec) {
            match Self::open(m, codec, s, None).and_then(|mut v| { v.try_one()?; drop(v); Self::open(m, codec, s, None) }) { Ok(v) => return Ok((v, no)), Err(e) => no.push((m, e.0)) }
        }
        err(no.last().map_or("nothing here can write this kind of video".into(), |n| n.1.clone()))
    }
    /// Some only fail at the first picture.
    fn try_one(&mut self) -> Result<()> {
        let mut f = Raw::picture(sys::AV_PIX_FMT_NV12 as i32, self.shape.w, self.shape.h)?;
        let h = self.shape.h;
        f.plane_mut(0, h).fill(60);
        f.plane_mut(1, h / 2).fill(128);
        let mut n = 0;
        for i in 0..4 { f.set_pts(i); n += self.send(&f, false)?.len(); f = f.own()?; }
        n += self.end()?.len();
        if n == 0 { err("it wrote nothing") } else { Ok(()) }
    }
    /// Which kind of pictures from memory it takes without turning them round.
    pub fn planar(&self) -> bool { self.maker.name == "libopenh264" }
    pub fn send(&mut self, f: &Raw, whole: bool) -> Result<Vec<Packet>> {
        unsafe {
            let mut f = f.again();
            if self.planar() && f.get().format == sys::AV_PIX_FMT_NV12 as i32 { f = split(&f)?; }
            if let Some(p) = &self.up { let g = p.take()?; ok(sys::av_hwframe_transfer_data(g.0, f.0, 0))?; (*g.0).pts = f.get().pts; f = g; }
            (*f.0).pict_type = if whole { sys::AV_PICTURE_TYPE_I } else { sys::AV_PICTURE_TYPE_NONE };
            let mut v = vec![];
            loop {
                let r = sys::avcodec_send_frame(self.ctx.0, f.0);
                if r == AGAIN { v.extend(self.ctx.packets()?); continue; }
                ok(r)?;
                break;
            }
            v.extend(self.ctx.packets()?);
            Ok(v)
        }
    }
    pub fn end(&mut self) -> Result<Vec<Packet>> { unsafe { sys::avcodec_send_frame(self.ctx.0, null()); } self.ctx.packets() }
    /// The length of one picture in the units of its packets.
    pub fn unit(&self) -> f64 { self.shape.fps.1 as f64 / self.shape.fps.0 as f64 }
}
impl Raw { /// Makes sure that nobody else sees what is changed.
    pub fn own(self) -> Result<Raw> { unsafe { ok(sys::av_frame_make_writable(self.0))?; } Ok(self) } }
/// Blue and red side by side become two planes.
fn split(f: &Raw) -> Result<Raw> {
    let (w, h) = (f.get().width as usize, f.get().height as usize);
    let o = Raw::picture(sys::AV_PIX_FMT_YUV420P as i32, w, h)?;
    unsafe {
        let (a, b) = (f.get(), o.get());
        for y in 0..h { std::ptr::copy_nonoverlapping(a.data[0].add(y * a.linesize[0] as usize), b.data[0].add(y * b.linesize[0] as usize), w); }
        for y in 0..h / 2 {
            let s = std::slice::from_raw_parts(a.data[1].add(y * a.linesize[1] as usize), w);
            let u = std::slice::from_raw_parts_mut(b.data[1].add(y * b.linesize[1] as usize), w / 2);
            let v = std::slice::from_raw_parts_mut(b.data[2].add(y * b.linesize[2] as usize), w / 2);
            for ((p, u), v) in s.chunks_exact(2).zip(u).zip(v) { *u = p[0]; *v = p[1]; }
        }
        (*o.0).pts = a.pts;
    }
    Ok(o)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Voice { /// For films to share.
    Aac(i64), /// Untouched, for recordings.
    Pcm, Flac }
/// Turns sound (pairs of numbers, 48,000 a second) into packets.
pub struct SoundOut { ctx: Ctx, wait: Vec<f32>, n: i64, step: usize, kind: Voice }
impl SoundOut {
    pub fn open(kind: Voice) -> Result<SoundOut> {
        unsafe {
            let enc = sys::avcodec_find_encoder(match kind { Voice::Aac(_) => sys::AV_CODEC_ID_AAC, Voice::Pcm => sys::AV_CODEC_ID_PCM_S16LE, Voice::Flac => sys::AV_CODEC_ID_FLAC });
            if enc.is_null() { return err("not built in"); }
            let ctx = Ctx(sys::avcodec_alloc_context3(enc));
            let x = &mut *ctx.0;
            x.sample_rate = RATE as i32;
            x.time_base = sys::AVRational { num: 1, den: RATE as i32 };
            sys::av_channel_layout_default(&mut x.ch_layout, 2);
            x.sample_fmt = if let Voice::Aac(b) = kind { x.bit_rate = b; sys::AV_SAMPLE_FMT_FLTP } else { sys::AV_SAMPLE_FMT_S16 };
            x.flags |= sys::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
            ok(sys::avcodec_open2(ctx.0, enc, null_mut()))?;
            let step = if x.frame_size > 0 { x.frame_size as usize } else { 480 };
            Ok(SoundOut { ctx, wait: vec![], n: 0, step, kind })
        }
    }
    pub fn push(&mut self, s: &[f32]) -> Result<Vec<Packet>> {
        self.wait.extend_from_slice(s);
        let mut v = vec![];
        let mut at = 0;
        while self.wait.len() - at >= self.step * 2 { v.extend(self.one(at, self.step)?); at += self.step * 2; }
        self.wait.drain(..at);
        Ok(v)
    }
    fn one(&mut self, at: usize, n: usize) -> Result<Vec<Packet>> {
        unsafe {
            let f = Raw::new();
            (*f.0).nb_samples = n as i32;
            (*f.0).format = (*self.ctx.0).sample_fmt;
            (*f.0).sample_rate = RATE as i32;
            sys::av_channel_layout_copy(&mut (*f.0).ch_layout, &(*self.ctx.0).ch_layout);
            ok(sys::av_frame_get_buffer(f.0, 0))?;
            let s = &self.wait[at..at + n * 2];
            if matches!(self.kind, Voice::Aac(_)) {
                let l = std::slice::from_raw_parts_mut((*f.0).data[0] as *mut f32, n);
                let r = std::slice::from_raw_parts_mut((*f.0).data[1] as *mut f32, n);
                for (i, p) in s.chunks_exact(2).enumerate() { l[i] = p[0].clamp(-1.0, 1.0); r[i] = p[1].clamp(-1.0, 1.0); }
            } else {
                let o = std::slice::from_raw_parts_mut((*f.0).data[0] as *mut i16, n * 2);
                for (o, x) in o.iter_mut().zip(s) { *o = (x * 32767.0).round().clamp(-32768.0, 32767.0) as i16; }
            }
            (*f.0).pts = self.n;
            self.n += n as i64;
            ok(sys::avcodec_send_frame(self.ctx.0, f.0))?;
        }
        self.ctx.packets()
    }
    pub fn end(&mut self) -> Result<Vec<Packet>> {
        let n = self.wait.len() / 2;
        let mut v = if n > 0 { self.one(0, n)? } else { vec![] };
        self.wait.clear();
        unsafe { sys::avcodec_send_frame(self.ctx.0, null()); }
        v.extend(self.ctx.packets()?);
        Ok(v)
    }
}

/// A file being written.
pub struct Film { ctx: *mut sys::AVFormatContext, tb: Vec<sys::AVRational>, open: bool, begun: bool }
unsafe impl Send for Film {}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Box_ { /// Opens everywhere; has to be finished to be any good.
    Mp4, /// What was written so far stays readable whatever happens.
    Mkv, Wav, Gif, Mov }
impl Film {
    pub fn create(p: &Path, kind: Box_) -> Result<Film> {
        unsafe {
            let n = name(p)?;
            let mut ctx = null_mut();
            let k = match kind { Box_::Mp4 => c"mp4", Box_::Mkv => c"matroska", Box_::Wav => c"wav", Box_::Gif => c"gif", Box_::Mov => c"mov" };
            ok(sys::avformat_alloc_output_context2(&mut ctx, null(), k.as_ptr(), n.as_ptr()))?;
            let f = Film { ctx, tb: vec![], open: false, begun: false };
            ok(sys::avio_open(&mut (*ctx).pb, n.as_ptr(), sys::AVIO_FLAG_WRITE as c_int))?;
            let mut f = f;
            f.open = true;
            match kind {
                Box_::Mp4 | Box_::Mov => { sys::av_opt_set((*ctx).priv_data, c"movflags".as_ptr(), c"+faststart".as_ptr(), 0); }
                Box_::Mkv => { sys::av_opt_set((*ctx).priv_data, c"cluster_time_limit".as_ptr(), c"1000".as_ptr(), 0); (*ctx).flags |= sys::AVFMT_FLAG_FLUSH_PACKETS as c_int; }
                _ => {}
            }
            Ok(f)
        }
    }
    fn add(&mut self, x: &Ctx, title: &str) -> Result<usize> {
        unsafe {
            let s = sys::avformat_new_stream(self.ctx, null());
            if s.is_null() { return err("no memory"); }
            ok(sys::avcodec_parameters_from_context((*s).codecpar, x.0))?;
            (*(*s).codecpar).codec_tag = if (*x.0).codec_id == sys::AV_CODEC_ID_HEVC && !(*self.ctx).oformat.is_null() && matches!(CStr::from_ptr((*(*self.ctx).oformat).name).to_bytes(), b"mp4" | b"mov") { u32::from_le_bytes(*b"hvc1") } else { 0 };
            (*s).time_base = (*x.0).time_base;
            (*s).avg_frame_rate = (*x.0).framerate;
            if !title.is_empty() { sys::av_dict_set(&mut (*s).metadata, c"title".as_ptr(), c(title).as_ptr(), 0); }
            self.tb.push((*x.0).time_base);
            Ok(self.tb.len() - 1)
        }
    }
    pub fn picture(&mut self, v: &VideoOut) -> Result<usize> { self.add(&v.ctx, "") }
    pub fn sound(&mut self, s: &SoundOut, title: &str) -> Result<usize> { self.add(&s.ctx, title) }
    pub fn note(&mut self, k: &str, v: &str) { unsafe { sys::av_dict_set(&mut (*self.ctx).metadata, c(k).as_ptr(), c(v).as_ptr(), 0); } }
    pub fn begin(&mut self) -> Result<()> { unsafe { ok(sys::avformat_write_header(self.ctx, null_mut()))?; } self.begun = true; Ok(()) }
    pub fn write(&mut self, stream: usize, p: Packet) -> Result<()> {
        unsafe {
            (*p.0).stream_index = stream as i32;
            sys::av_packet_rescale_ts(p.0, self.tb[stream], (**(*self.ctx).streams.add(stream)).time_base);
            ok(sys::av_interleaved_write_frame(self.ctx, p.0))?;
        }
        Ok(())
    }
    pub fn size(&self) -> u64 { unsafe { if (*self.ctx).pb.is_null() { 0 } else { (*(*self.ctx).pb).pos.max(0) as u64 } } }
    pub fn finish(mut self) -> Result<()> { self.close() }
    fn close(&mut self) -> Result<()> {
        let mut r = Ok(());
        unsafe {
            if self.begun { self.begun = false; r = ok(sys::av_write_trailer(self.ctx)).map(|_| ()); }
            if self.open { self.open = false; let e = ok(sys::avio_closep(&mut (*self.ctx).pb)).map(|_| ()); r = r.and(e); }
        }
        r
    }
}
impl Drop for Film { fn drop(&mut self) { let _ = self.close(); unsafe { sys::avformat_free_context(self.ctx) } } }

/// Writes what a file holds into a new one without touching picture or sound. Gives a cut-off recording its index back.
pub fn rewrite(from: &Path, to: &Path, kind: Box_) -> Result<()> {
    let i = Input::open(from)?;
    let mut o = Film::create(to, kind)?;
    unsafe {
        let mut map = vec![];
        for s in i.streams() {
            let s = &**s;
            if !matches!((*s.codecpar).codec_type, x if x == sys::AVMEDIA_TYPE_VIDEO || x == sys::AVMEDIA_TYPE_AUDIO) { map.push(None); continue; }
            let n = sys::avformat_new_stream(o.ctx, null());
            ok(sys::avcodec_parameters_copy((*n).codecpar, s.codecpar))?;
            (*(*n).codecpar).codec_tag = 0;
            (*n).time_base = s.time_base;
            (*n).avg_frame_rate = s.avg_frame_rate;
            sys::av_dict_copy(&mut (*n).metadata, s.metadata, 0);
            o.tb.push(s.time_base);
            map.push(Some(o.tb.len() - 1));
        }
        o.begin()?;
        loop {
            let p = Packet::new();
            if sys::av_read_frame(i.0, p.0) < 0 { break; }
            if let Some(Some(n)) = map.get((*p.0).stream_index as usize) { o.write(*n, p)?; }
        }
    }
    o.finish()
}
