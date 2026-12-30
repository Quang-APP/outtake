//! Writes a project out as a film. Painting, bringing pictures back from the card and packing them run side by side.
use crate::{gifs, import, store};
use outtake_core::{diary, Fps, Media, MediaKind, Project, SAMPLE, SEC, T, samples, secs};
use outtake_ff::{Box_, Codec, Film, Raw, Rate, Shape, SoundOut, VideoOut, Voice, sys};
use outtake_render::{Comp, Feed, Gpu, wgpu};
use outtake_sound::mix::Mixer;
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, mpsc}, time::Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Kind { #[default] Film, Gif, Sound, /// One picture.
    Picture }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Pack { #[default] H264, Hevc, Av1 }
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Order { pub kind: Kind, pub pack: Pack, pub w: u32, pub h: u32, pub fps: Fps, /// Millions of bits a second; 0 for "as many as it takes".
    pub mbit: f32, /// 0 best, 51 worst, when no number of bits is given.
    pub look: u8, pub kbit: u32, pub range: Option<(T, T)>, pub path: PathBuf }
pub struct Preset { pub id: &'static str, pub name: &'static str, pub about: &'static str, pub kind: Kind, /// The shorter side.
    pub side: u32, pub fps: i32, pub mbit: f32, pub kbit: u32, /// Longest film the place takes, in seconds.
    pub most: f64 }
pub const PRESETS: &[Preset] = &[
    Preset { id: "youtube", name: "YouTube", about: "As sharp as the project, sound at 384 kbit", kind: Kind::Film, side: 0, fps: 60, mbit: -1.0, kbit: 384, most: 43_200.0 },
    Preset { id: "tiktok", name: "TikTok, Reels, Shorts", about: "1080 wide, small enough to send from a phone", kind: Kind::Film, side: 1080, fps: 60, mbit: 14.0, kbit: 192, most: 600.0 },
    Preset { id: "steam", name: "Steam trailer", about: "1920 × 1080, 20 Mbit, what Steam asks for", kind: Kind::Film, side: 1080, fps: 60, mbit: 20.0, kbit: 192, most: 0.0 },
    Preset { id: "steampic", name: "Steam page clip", about: "1170 wide, silent, up to 12 seconds", kind: Kind::Film, side: 0, fps: 30, mbit: 4.0, kbit: 0, most: 12.0 },
    Preset { id: "best", name: "To keep", about: "Hardly any loss, a large file", kind: Kind::Film, side: 0, fps: 0, mbit: 0.0, kbit: 320, most: 0.0 },
    Preset { id: "gif", name: "GIF", about: "For chats, forums and devlogs", kind: Kind::Gif, side: 360, fps: 20, mbit: 0.0, kbit: 0, most: 30.0 },
    Preset { id: "sound", name: "Only the sound", about: "WAV, nothing lost", kind: Kind::Sound, side: 0, fps: 0, mbit: 0.0, kbit: 0, most: 0.0 },
];
/// What YouTube recommends, for these sizes and rates.
fn youtube(side: u32, fps: f64) -> f32 { let fast = fps > 31.0; match side { 0..=480 => 4.0, 481..=720 => if fast { 7.5 } else { 5.0 }, 721..=1080 => if fast { 15.0 } else { 10.0 }, 1081..=1440 => if fast { 30.0 } else { 20.0 }, _ => if fast { 66.0 } else { 45.0 } } }
fn even(v: f64) -> u32 { (((v / 2.0).round() as u32) * 2).max(16) }
impl Order {
    pub fn from(p: &Project, s: &Preset, path: PathBuf) -> Order {
        let short = p.w.min(p.h);
        let k = if s.id == "steampic" { 1170.0 / p.w as f64 } else if s.side > 0 { s.side as f64 / short as f64 } else { 1.0 };
        let k = if s.kind == Kind::Gif { k.min(640.0 / p.w.max(p.h) as f64).min(1.0) } else { k };
        let (w, h) = (even(p.w as f64 * k), even(p.h as f64 * k));
        let fps = if s.fps > 0 && p.fps.f() > s.fps as f64 + 0.5 { Fps::new(s.fps) } else { p.fps };
        let mbit = if s.mbit < 0.0 { youtube(w.min(h), fps.f()) } else { s.mbit };
        Order { kind: s.kind, pack: Pack::H264, w, h, fps, mbit, look: 16, kbit: s.kbit, range: None, path }
    }
    pub fn ext(&self) -> &'static str { match self.kind { Kind::Film => "mp4", Kind::Gif => "gif", Kind::Sound => "wav", Kind::Picture => "png" } }
    /// About how many bytes it will take.
    pub fn guess(&self, long: T) -> u64 { let s = secs(long); (s * match self.kind { Kind::Film => { let v = if self.mbit > 0.0 { self.mbit as f64 * 1e6 } else { self.w as f64 * self.h as f64 * self.fps.f().powf(0.75) * 0.7 }; (v + self.kbit as f64 * 1000.0) / 8.0 } Kind::Sound => 192_000.0, Kind::Gif => self.w as f64 * self.h as f64 * self.fps.f() * 0.35, Kind::Picture => 0.0 }) as u64 }
}
#[derive(Default)]
pub struct Progress { pub done: AtomicU64, pub all: AtomicU64, pub stop: AtomicBool, /// Who packs the pictures.
    pub maker: Mutex<String>, /// Why the graphics card didn't.
    pub refused: Mutex<Vec<String>> }
pub const STOPPED: &str = "stopped";

/// Identity of a specific existing output, captured only when the user explicitly
/// confirms replacement. Ordinary exports (including MCP) never replace files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputStamp { bytes:u64, modified:std::time::SystemTime, #[cfg(unix)] inode:(u64,u64) }
pub fn output_stamp(path:&Path)->Option<OutputStamp>{
    let meta=std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file(){return None}
    #[cfg(unix)] use std::os::unix::fs::MetadataExt;
    Some(OutputStamp{bytes:meta.len(),modified:meta.modified().ok()?,#[cfg(unix)] inode:(meta.dev(),meta.ino())})
}
pub fn run(g: &Arc<Gpu>, p: &Project, o: &Order, pr: &Progress) -> Result<(), String> { run_inner(Some(g), p, o, pr, None) }
/// Export sound without initializing graphics; useful to headless callers.
pub fn run_audio(p: &Project, o: &Order, pr: &Progress) -> Result<(), String> {
    if o.kind != Kind::Sound { return Err("Expected sound-only export".into()); }
    run_inner(None, p, o, pr, None)
}
fn run_inner(g: Option<&Arc<Gpu>>, p: &Project, o: &Order, pr: &Progress, replace:Option<OutputStamp>) -> Result<(), String> {
    let (a, z) = o.range.unwrap_or((0, p.end()));
    let z = z.min(p.end().max(a));
    if z <= a && o.kind != Kind::Picture { return Err("There is nothing on the timeline yet".into()); }
    let _lock = if let Some(stamp) = &replace {
        let parent=o.path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let file=parent.join(format!(".{}.outtake-export.lock",o.path.file_name().ok_or("Invalid output filename")?.to_string_lossy()));
        let lock=std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(file).map_err(|e|e.to_string())?;
        lock.try_lock().map_err(|_|"Another Outtake is using this output".to_string())?;
        if output_stamp(&o.path).as_ref()!=Some(stamp){return Err("Existing output changed; confirm replacement again".into())}
        Some(lock)
    } else { if std::fs::symlink_metadata(&o.path).is_ok() { return Err("Destination already exists; choose a new filename".into()); } None };
    let staging = store::Staging::new(&o.path).map_err(|e| e.to_string())?;
    let tmp = &staging.file;
    // Never over a file that the project itself is made of.
    let me = o.path.canonicalize().ok();
    if me.is_some() && p.media.iter().any(|m| Path::new(&m.path).canonicalize().ok() == me) { return Err("That file is used in this project. Choose another name.".into()); }
    if let Some(d) = o.path.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    let r = match o.kind { Kind::Film => film(g.ok_or("GPU required")?, p, o, a, z, &tmp, pr, None), Kind::Gif => gif(g.ok_or("GPU required")?, p, o, a, z, &tmp, pr), Kind::Sound => sound(p, a, z, &tmp, pr), Kind::Picture => still(g.ok_or("GPU required")?, p, o, a, &tmp) };
    let r = r.and_then(|()| if pr.stop.load(Relaxed) { Err(STOPPED.into()) } else { if let Some(stamp)=replace { if output_stamp(&o.path)!=Some(stamp) { return Err("Existing output changed during export; choose a new filename".into()); } staging.replace(&o.path).map_err(|e|e.to_string()) } else { staging.publish_new(&o.path).map_err(|e| e.to_string()) } });
    r.map_err(|e| if crate::store::full(&e) { "The disk is full".into() } else { e })
}
struct Painter<'a> { comp: Comp, feed: Feed, p: &'a Project, o: &'a Order }
impl<'a> Painter<'a> {
    fn new(g: &Arc<Gpu>, p: &'a Project, o: &'a Order) -> Self {
        let mut feed = Feed::new(g.clone(), || {});
        feed.exact = true;
        for m in &p.media { if let Some(t) = import::take(m) { feed.takes.insert(m.id, Arc::new(t)); } }
        let mut comp=Comp::new(g.clone());comp.offline=true;
        Painter { comp, feed, p, o }
    }
    fn paint(&mut self, t: T) -> Result<Arc<outtake_render::Sheet>, String> { self.feed.ready(self.p, t, self.o.fps.time(1) as f64 / self.p.fps.one() as f64, false); let sheet = self.comp.paint(self.p, t, self.o.w, self.o.h, &mut self.feed); if let Some(e) = self.feed.take_error() { Err(e) } else { Ok(sheet) } }
    fn rgba(&mut self, g: &Gpu, t: T, out: &wgpu::Texture) -> Result<Vec<u8>, String> { let s = self.paint(t)?; self.comp.show(&s, &out.create_view(&Default::default()), self.o.w, self.o.h, false); Ok(g.read(out)) }
}
/// Bound the combined mapped-staging and queued NV12 frames to an adaptive
/// resolution-dependent budget. The compositor and decoder use separate memory.
fn queue_depth(w: u32, h: u32, software: bool) -> usize {
    let frame = u64::from(w.next_multiple_of(256)) * u64::from(h) * 3 / 2;
    let budget = if software { 64 << 20 } else { 128 << 20 };
    ((budget / frame.max(1) / 2) as usize).clamp(1, if software { 2 } else { 4 })
}
/// One picture on its way back from the card.
struct Slot { b: wgpu::Buffer, ready: Arc<AtomicBool>, n: i64, at: Option<wgpu::SubmissionIndex> }
fn film(g: &Arc<Gpu>, p: &Project, o: &Order, a: T, z: T, to: &Path, pr: &Progress, gop: Option<i32>) -> Result<(), String> {
    let say = |e: outtake_ff::Error| e.0;
    let (w, h) = (o.w & !1, o.h & !1);
    let n = ((z - a) as f64 / SEC as f64 * o.fps.f()).ceil().max(1.0) as i64;
    pr.all.store(n as u64, Relaxed);
    let codec = match o.pack { Pack::H264 => Codec::H264, Pack::Hevc => Codec::Hevc, Pack::Av1 => Codec::Av1 };
    let shape = Shape { w: w as usize, h: h as usize, fps: (o.fps.n, o.fps.d), rate: if o.mbit > 0.0 { Rate::Bits((o.mbit * 1e6) as i64) } else { Rate::Look(o.look) }, gop: gop.unwrap_or((o.fps.f() / 2.0).round().max(1.0) as i32), live: false };
    let (mut v, no) = VideoOut::best(codec, shape).map_err(say)?;
    *pr.maker.lock().unwrap() = v.maker.label.into();
    *pr.refused.lock().unwrap() = no.iter().map(|(m, e)| format!("{}: {e}", m.label)).collect();
    let audio = o.kbit > 0 && p.sounds.iter().any(|t| !t.clips.is_empty());
    let mut au = if audio { Some(SoundOut::open(Voice::Aac(o.kbit as i64 * 1000)).map_err(say)?) } else { None };
    let mut f = Film::create(to, Box_::Mp4).map_err(say)?;
    let vs = f.picture(&v).map_err(say)?;
    let sound_on = au.as_ref().map(|s| f.sound(s, "")).transpose().map_err(say)?;
    f.note("encoder", "Outtake");
    f.begin().map_err(say)?;
    // On a software adapter GPU staging buffers also occupy system RAM.
    // Two in flight suffice; dedicated hardware keeps the normal queue depth.
    let depth = queue_depth(w, h, g.soft);
    let (tx, rx) = mpsc::sync_channel::<Raw>(depth);
    let project = Arc::new(p.clone());
    let fps = o.fps;
    std::thread::scope(|sc| {
        let pack = sc.spawn(move || -> Result<(), String> {
            let mut m = Mixer::new_offline(project);
            let first = samples(a);
            let end = samples(z);
            // What the limiter holds back at first is thrown away, so that sound and picture stay together.
            let skip = outtake_sound::effects::Lid::DELAY;
            let (mut at, mut left, mut s) = (first, skip, vec![]);
            for r in rx {
                let i = r.pts();
                for p in v.send(&r, false).map_err(say)? { f.write(vs, p).map_err(say)?; }
                if let (Some(au), Some(on)) = (&mut au, sound_on) {
                    let to = (first + samples(fps.time(i + 1))).min(end) + skip as i64;
                    if to > at {
                        s.clear();
                        // The mixer works in whole pieces.
                        let n = ((to - at) as usize).next_multiple_of(outtake_sound::mix::STEP);
                        m.stretch(at, &mut s, n); if let Some(e) = m.take_error() { return Err(e); }
                        at += n as i64;
                        let cut = left.min(s.len() / 2);
                        left -= cut;
                        let over = ((at - skip as i64 - end).max(0) as usize).min(s.len() / 2 - cut);
                        for p in au.push(&s[cut * 2..s.len() - over * 2]).map_err(say)? { f.write(on, p).map_err(say)?; }
                    }
                }
            }
            for p in v.end().map_err(say)? { f.write(vs, p).map_err(say)?; }
            if let (Some(au), Some(on)) = (&mut au, sound_on) { for p in au.end().map_err(say)? { f.write(on, p).map_err(say)?; } }
            f.finish().map_err(say)
        });
        let mut paint = Painter::new(g, p, o);
        use wgpu::{BufferUsages as B, TextureFormat as F, TextureUsages as U};
        let y = g.texture(w, h, F::R8Unorm, U::RENDER_ATTACHMENT | U::COPY_SRC);
        let uv = g.texture(w / 2, h / 2, F::Rg8Unorm, U::RENDER_ATTACHMENT | U::COPY_SRC);
        let (yv, uvv) = (y.create_view(&Default::default()), uv.create_view(&Default::default()));
        let row = w.next_multiple_of(256);
        let size = (row * h * 3 / 2) as u64;
        let mut free: Vec<wgpu::Buffer> = (0..depth).map(|_| g.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: B::COPY_DST | B::MAP_READ, mapped_at_creation: false })).collect();
        let mut way: VecDeque<Slot> = VecDeque::new();
        let mut done = || -> Result<(), String> {
            let give = |way: &mut VecDeque<Slot>, free: &mut Vec<wgpu::Buffer>, wait: bool| -> Result<(), String> {
                let Some(s) = way.front() else { return Ok(()) };
                if !s.ready.load(Relaxed) { if !wait { return Ok(()); } let _ = g.device.poll(wgpu::PollType::Wait { submission_index: s.at.clone(), timeout: None }); }
                let s = way.pop_front().unwrap();
                let mut r = Raw::picture(sys::AV_PIX_FMT_NV12 as i32, w as usize, h as usize).map_err(say)?;
                {
                    let m = s.b.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
                    for (n, rows) in [(0usize, h as usize), (1, h as usize / 2)] {
                        let st = r.stride(n);
                        let off = if n == 0 { 0 } else { (row * h) as usize };
                        let d = r.plane_mut(n, rows);
                        for k in 0..rows { d[k * st..][..w as usize].copy_from_slice(&m[off + k * row as usize..][..w as usize]); }
                    }
                }
                s.b.unmap();
                free.push(s.b);
                r.set_pts(s.n);
                pr.done.store(s.n as u64 + 1, Relaxed);
                tx.send(r).map_err(|_| "packing stopped".to_string())
            };
            for i in 0..n {
                if pr.stop.load(Relaxed) { return Err(STOPPED.into()); }
                let sheet = paint.paint(a + fps.time(i))?;
                while free.is_empty() { give(&mut way, &mut free, true)?; }
                let b = free.pop().unwrap();
                let mut e = g.device.create_command_encoder(&Default::default());
                paint.comp.film(&mut e, &sheet, &yv, &uvv, w, h, i);
                let lay = |offset| wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(row), rows_per_image: None };
                e.copy_texture_to_buffer(y.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &b, layout: lay(0) }, y.size());
                e.copy_texture_to_buffer(uv.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &b, layout: lay((row * h) as u64) }, uv.size());
                let at = g.queue.submit([e.finish()]);
                let ready = Arc::new(AtomicBool::new(false));
                let r = ready.clone();
                b.slice(..).map_async(wgpu::MapMode::Read, move |x| if x.is_ok() { r.store(true, Relaxed) });
                way.push_back(Slot { b, ready, n: i, at: Some(at) });
                let _ = g.device.poll(wgpu::PollType::Poll);
                give(&mut way, &mut free, false)?;
            }
            while !way.is_empty() { give(&mut way, &mut free, true)?; }
            Ok(())
        };
        let r = done();
        drop(done);
        drop(tx);
        let q = pack.join().map_err(|_| "packing broke off".to_string())?;
        // Why the packing stopped says more than that it did.
        match (r, q) { (Err(e), _) if e != "packing stopped" => Err(e), (_, Err(e)) => Err(e), (r, _) => r }
    })
}
fn gif(g: &Arc<Gpu>, p: &Project, o: &Order, a: T, z: T, to: &Path, pr: &Progress) -> Result<(), String> {
    let out = g.texture(o.w, o.h, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
    let mut paint = Painter::new(g, p, o);
    // Times in a GIF are hundredths of a second: whole ones, or players make them slow.
    let step = (100.0 / o.fps.f()).round().max(2.0) as u16;
    let n = ((secs(z - a) * 100.0) / step as f64).ceil().max(1.0) as i64;
    let t = |i: i64| a + i * step as i64 * SEC / 100;
    let look = n.min(24);
    pr.all.store((n + look) as u64, Relaxed);
    let mut c = gifs::Colors::default();
    for i in 0..look { if pr.stop.load(Relaxed) { return Err(STOPPED.into()); } c.look(&paint.rgba(g, t(i * n / look), &out)?); pr.done.fetch_add(1, Relaxed); }
    let f = std::io::BufWriter::new(std::fs::File::create(to).map_err(|e| e.to_string())?);
    let mut w = gifs::Gif::new(f, o.w as usize, o.h as usize, c.pick())?;
    for i in 0..n { if pr.stop.load(Relaxed) { return Err(STOPPED.into()); } w.add(&paint.rgba(g, t(i), &out)?, step)?; pr.done.fetch_add(1, Relaxed); }
    w.end()
}
fn sound(p: &Project, a: T, z: T, to: &Path, pr: &Progress) -> Result<(), String> {
    let say = |e: outtake_ff::Error| e.0;
    let mut au = SoundOut::open(Voice::Pcm).map_err(say)?;
    let mut f = Film::create(to, Box_::Wav).map_err(say)?;
    let s = f.sound(&au, "").map_err(say)?;
    f.begin().map_err(say)?;
    let mut m = Mixer::new_offline(Arc::new(p.clone()));
    let skip = outtake_sound::effects::Lid::DELAY as i64;
    let (first, end) = (samples(a), samples(z));
    pr.all.store((end - first) as u64, Relaxed);
    let mut at = first;
    let mut b = vec![];
    while at < end + skip {
        if pr.stop.load(Relaxed) { return Err(STOPPED.into()); }
        b.clear();
        let n = 48_000;
        m.stretch(at, &mut b, n as usize); if let Some(e) = m.take_error() { return Err(e); }
        let cut = if at == first { skip } else { 0 };
        let over = (at + n - skip - end).max(0);
        for p in au.push(&b[cut as usize * 2..(n - over).max(cut) as usize * 2]).map_err(say)? { f.write(s, p).map_err(say)?; }
        at += n;
        pr.done.store((at - first) as u64, Relaxed);
    }
    for p in au.end().map_err(say)? { f.write(s, p).map_err(say)?; }
    let _ = SAMPLE;
    f.finish().map_err(say)
}
fn still(g: &Arc<Gpu>, p: &Project, o: &Order, a: T, to: &Path) -> Result<(), String> {
    let out = g.texture(o.w, o.h, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
    let d = Painter::new(g, p, o).rgba(g, a, &out)?;
    picture(to, o.w, o.h, &d)
}
pub fn picture(to: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let f = std::io::BufWriter::new(std::fs::File::create(to).map_err(|e| e.to_string())?);
    let mut e = png::Encoder::new(f, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().and_then(|mut w| w.write_image_data(rgba)).map_err(|e| e.to_string())
}
/// A small copy of a film, quick to jump around in. The preview uses it, a finished film never does.
pub fn light_path(m: &Media) -> Option<PathBuf> {
    let d = std::fs::metadata(&m.path).ok()?;
    let t = d.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(store::cache().join("light").join(format!("{:016x}.mp4", store::hash(&format!("{} {} {t}", m.path, d.len())))))
}
pub fn can_light(m: &Media) -> bool { m.kind == MediaKind::Film && m.turn == 0 && !m.alpha && m.w.min(m.h) > 540 && m.long > 0 }
/// Whether it is large enough to make one unasked.
pub fn wants_light(m: &Media) -> bool { can_light(m) && m.long > 20 * SEC && (m.w.min(m.h) > 1440 || m.gop > 3 * SEC) }
fn light(g: &Arc<Gpu>, m: &Media, to: &Path, pr: &Progress) -> Result<(), String> {
    let dir = to.parent().ok_or("no name")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // The oldest go when they take more than 20 GB.
    let mut all: Vec<(std::time::SystemTime, u64, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| { let d = e.metadata().ok()?; Some((d.accessed().or(d.modified()).ok()?, d.len(), e.path())) }).collect();
    all.sort();
    let mut sum: u64 = all.iter().map(|a| a.1).sum();
    for (_, n, f) in all { if sum < 20_000_000_000 { break; } if std::fs::remove_file(f).is_ok() { sum -= n; } }
    let k = 540.0 / m.w.min(m.h) as f64;
    let fps = m.fps.unwrap_or(Fps::new(60));
    let (w, h) = (even(m.w as f64 * k), even(m.h as f64 * k));
    let mut p = Project::new("", w, h, fps);
    let mut film_ = m.clone();
    (film_.sounds, film_.take) = (vec![], None);
    let id = p.add_media(film_);
    p.add_file(id, 0, None, None);
    if to.exists() { return Ok(()); }
    let staging = store::Staging::new(to).map_err(|e| e.to_string())?;
    let tmp = &staging.file;
    let o = Order { kind: Kind::Film, pack: Pack::H264, w, h, fps, mbit: 0.0, look: 24, kbit: 0, range: None, path: to.into() };
    let r = film(g, &p, &o, 0, p.end(), &tmp, pr, Some((fps.f() / 5.0).round().max(1.0) as i32)).and_then(|()| { if pr.stop.load(Relaxed) { Err(STOPPED.into()) } else { match staging.publish_new(to) { Ok(()) => Ok(()), Err(_) if to.exists() => Ok(()), Err(e) => Err(e.to_string()) } } });
    r
}
/// Runs in the background; ask `progress` how far it is.
pub struct Task { pub progress: Arc<Progress>, pub order: Order, pub begun: Instant, thread: Option<std::thread::JoinHandle<Result<(), String>>>, start_error: Option<String> }
impl Task {
    pub fn start(g: Arc<Gpu>, p: Arc<Project>, order: Order, wake: impl Fn() + Send + 'static) -> Task { Self::start_replace(g,p,order,None,wake) }
    pub fn start_replace(g:Arc<Gpu>,p:Arc<Project>,order:Order,replace:Option<OutputStamp>,wake:impl Fn()+Send+'static)->Task { let progress = Arc::new(Progress::default()); let (pr, o) = (progress.clone(), order.clone()); let thread = std::thread::Builder::new().name("export".into()).spawn(move || { diary::line(&format!("export {}x{} at {} fps, {:?} {:?}", o.w, o.h, o.fps.f(), o.kind, o.pack)); let r = run_inner(Some(&g), &p, &o, &pr, replace); diary::line(&match &r { Ok(()) => "export done".to_string(), Err(e) => format!("export ended: {e}") }); wake(); r }); let start_error = thread.as_ref().err().map(|e| e.to_string()); Task { progress, order, begun: Instant::now(), thread: thread.ok(), start_error } }
    /// Makes the light copy of a film.
    pub fn light(g: Arc<Gpu>, m: Media, wake: impl Fn() + Send + 'static) -> Option<Task> {
        let path = light_path(&m)?;
        let progress = Arc::new(Progress::default());
        let pr = progress.clone();
        let order = Order { kind: Kind::Film, pack: Pack::H264, w: 0, h: 0, fps: Fps::new(60), mbit: 0.0, look: 24, kbit: 0, range: None, path: path.clone() };
        let thread = std::thread::Builder::new().name("light".into()).spawn(move || { crate::strips::slowly(); let r = light(&g, &m, &path, &pr); wake(); r });
        let start_error = thread.as_ref().err().map(|e| e.to_string());
        Some(Task { progress, order, begun: Instant::now(), thread: thread.ok(), start_error })
    }
    pub fn share(&self) -> f32 { (self.progress.done.load(Relaxed) as f32 / self.progress.all.load(Relaxed).max(1) as f32).clamp(0.0, 1.0) }
    /// Seconds that are left, once that can be said.
    pub fn left(&self) -> Option<f64> { let (k, t) = (self.share() as f64, self.begun.elapsed().as_secs_f64()); (k > 0.02 && t > 1.5).then(|| t / k * (1.0 - k)) }
    pub fn finished(&mut self) -> Option<Result<(), String>> { if let Some(e) = self.start_error.take() { return Some(Err(e)); } if self.thread.as_ref().is_some_and(|t| t.is_finished()) { self.join() } else { None } }
    pub fn join(&mut self) -> Option<Result<(), String>> { self.start_error.take().map(Err).or_else(|| self.thread.take().map(|t| t.join().unwrap_or_else(|_| Err("It broke off".into())))) }
    pub fn stop(&self) { self.progress.stop.store(true, Relaxed); }
}
impl Drop for Task { fn drop(&mut self) { self.stop(); } }

#[cfg(test)] mod tests { use super::*; #[test] fn export_queue_budget_scales_with_pixel_count() { assert_eq!(queue_depth(1920,1080,true),2); assert_eq!(queue_depth(1920,1080,false),4); assert!(queue_depth(3840,2160,true)<=2); assert_eq!(queue_depth(8192,8192,true),1); assert_eq!(queue_depth(8192,8192,false),1); } }
