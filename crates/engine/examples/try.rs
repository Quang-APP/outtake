//! For looking for faults by hand: reads every file that is named, looks at it, and writes it out again into the first folder.
use outtake_core::{Fps, Project, SEC};
use outtake_engine::{export::*, import};
use std::{path::PathBuf, sync::Arc, time::Instant};
fn main() {
    outtake_ff::hush();
    let g = outtake_render::Gpu::alone().unwrap();
    let mut a = std::env::args().skip(1);
    let out = PathBuf::from(a.next().unwrap());
    let _ = std::fs::create_dir_all(&out);
    for f in a.map(PathBuf::from) {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let t0 = Instant::now();
        let m = match import::find(&f) { Ok(x) => x.media, Err(e) => { println!("{name:32} NO  {e}"); continue; } };
        let what = format!("{:?} {}x{} turn {} {} {:.2}s sounds {}", m.kind, m.w, m.h, m.turn, m.fps.map_or("-".into(), |f| format!("{:.3}", f.f())), m.long as f64 / SEC as f64, m.sounds.len());
        let mut p = Project::new("", 640, 360, Fps::new(60));
        let id = p.add_media(m);
        let ids = p.add_file(id, 0, None, None);
        // OUTTAKE_TRY=back, or a speed.
        match std::env::var("OUTTAKE_TRY").as_deref() { Ok("back") => for i in &ids { if let Some(c) = p.clip_mut(*i) { c.back = true; } }, Ok("presets") => {
            p.w = 1920; p.h = 1080;
            for wide in [true, false] { if !wide { (p.w, p.h) = (1080, 1920); } for s in PRESETS { let mut o = Order::from(&p, s, out.join(format!("{}{}", s.id, if wide { "" } else { "-tall" }))); o.path.set_extension(o.ext()); let t0 = Instant::now(); let mut t = Task::start(g.clone(), Arc::new(p.clone()), o.clone(), || {}); let r = loop { if let Some(r) = t.finished() { break r; } std::thread::sleep(std::time::Duration::from_millis(5)); }; println!("{:10} {}x{} {:?} {:.1}s guess {} kB real {} kB, {}", s.id, o.w, o.h, r, t0.elapsed().as_secs_f32(), o.guess(p.end()) / 1000, std::fs::metadata(&o.path).map_or(0, |m| m.len()) / 1000, t.progress.maker.lock().unwrap()); } }
            continue;
        } Ok(k) => { let k: f32 = k.parse().unwrap(); p.pace(&p.tied(&ids), k); } _ => {} }
        let only = p.pictures.iter().all(|t| t.clips.is_empty());
        let o = Order { kind: if only { Kind::Sound } else { Kind::Film }, pack: Pack::H264, w: 640, h: 360, fps: Fps::new(60), mbit: 0.0, look: 20, kbit: 192, range: None, path: out.join(format!("{name}.{}", if only { "m4a" } else { "mp4" })) };
        let end = p.end() as f64 / SEC as f64;
        let mut t = Task::start(g.clone(), Arc::new(p), o, || {});
        let r = loop { if let Some(r) = t.finished() { break r; } std::thread::sleep(std::time::Duration::from_millis(5)); };
        println!("{name:32} {what} -> {end:.2}s {r:?} in {:.2}s", t0.elapsed().as_secs_f32());
    }
}
