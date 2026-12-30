//! From files over a project to a finished film, and back.
use outtake_core::*;
use outtake_engine::{export::{self, Kind, Order, Pack, Progress}, import, play::Player, store, strips};
use outtake_ff::{Box_, Codec, Film, Listener, Raw, Rate, Reader, Shape, SoundOut, VideoOut, Want, sys};
use outtake_render::Gpu;
use std::{path::{Path, PathBuf}, sync::Arc};

fn at(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("outtake-engine-{}", std::process::id())); unsafe { std::env::set_var("OUTTAKE_DATA", d.join("data")) }; std::fs::create_dir_all(&d).unwrap(); d.join(n) }
/// Once a second a white picture and, with it, a beep.
fn claps(p: &Path, secs: i64, fps: (i32, i32)) {
    let s = Shape { w: 640, h: 360, fps, rate: Rate::Look(20), gop: 30, live: false };
    let (mut v, _) = VideoOut::best(Codec::H264, s).unwrap();
    let mut a = SoundOut::open(outtake_ff::Voice::Pcm).unwrap();
    let mut f = Film::create(p, Box_::Mkv).unwrap();
    let vs = f.picture(&v).unwrap();
    let on = f.sound(&a, "Game").unwrap();
    f.begin().unwrap();
    let r = fps.0 as f64 / fps.1 as f64;
    let mut done = 0i64;
    for i in 0..(secs as f64 * r) as i64 {
        let t = i as f64 / r;
        let white = (t + 1e-6).fract() < 1.0 / r - 1e-6;
        let mut x = Raw::picture(sys::AV_PIX_FMT_NV12 as i32, 640, 360).unwrap();
        x.plane_mut(0, 360).fill(if white { 235 } else { 16 });
        x.plane_mut(1, 180).fill(128);
        x.set_pts(i);
        for p in v.send(&x, false).unwrap() { f.write(vs, p).unwrap(); }
        let to = ((i + 1) as f64 / r * 48_000.0).round() as i64;
        let b: Vec<f32> = (done..to).flat_map(|n| { let u = (n % 48_000) as f32 / 48_000.0; let x = if u < 0.02 { (u * 1000.0 * std::f32::consts::TAU).sin() * 0.7 } else { 0.0 }; [x, x] }).collect();
        done = to;
        for p in a.push(&b).unwrap() { f.write(on, p).unwrap(); }
    }
    for p in v.end().unwrap() { f.write(vs, p).unwrap(); }
    for p in a.end().unwrap() { f.write(on, p).unwrap(); }
    f.finish().unwrap();
}
fn order(p: &Path, w: u32, h: u32, fps: Fps) -> Order { Order { kind: Kind::Film, pack: Pack::H264, w, h, fps, mbit: 0.0, look: 18, kbit: 192, range: None, path: p.into() } }
/// Times of the white pictures and of the beeps, in seconds.
fn seen(p: &Path) -> (Vec<f64>, Vec<f64>) {
    let mut r = Reader::open(p, Want::default()).unwrap();
    let (mut v, mut dark) = (vec![], true);
    while let Some(f) = r.forward().unwrap() { let (d, s) = f.plane(0); let y = d[f.h / 2 * s + f.w / 2]; if y > 150 && dark { v.push(f.t as f64 / 1e6); } dark = y < 100; }
    let mut l = Listener::open(p, 1).unwrap();
    let mut b = vec![0f32; 960];
    let (mut a, mut n, mut quiet) = (vec![], 0i64, 9999);
    loop { let k = l.read(&mut b).unwrap(); if k == 0 { break; } for x in b[..k * 2].chunks_exact(2) { if x[0].abs() > 0.08 { if quiet > 4800 { a.push(n as f64 / 48_000.0); } quiet = 0; } else { quiet += 1; } n += 1; } }
    (v, a)
}

#[test]
fn picture_and_sound_stay_together() {
    let src = at("claps.mkv");
    claps(&src, 8, (60, 1));
    let found = import::find(&src).unwrap().media;
    assert_eq!((found.w, found.h, found.fps, found.sounds.len(), found.sounds[0].name.as_str()), (640, 360, Some(Fps::new(60)), 1, "Game"));
    let mut p = Project::new("claps", 1280, 720, Fps::new(60));
    let m = p.add_media(found);
    let ids = p.add_file(m, 0, None, None);
    // Out goes a piece in the middle; the claps after it come earlier by as much.
    p.cut_out(from_secs(2.5), from_secs(4.25));
    let _ = ids;
    let g = Gpu::alone().unwrap();
    let out = at("claps.mp4");
    let pr = Progress::default();
    let t = std::time::Instant::now();
    export::run(&g, &p, &order(&out, 1280, 720, Fps::new(60)), &pr).unwrap();
    println!("6.25 s of 720p60 in {:?} by {}", t.elapsed(), pr.maker.lock().unwrap());
    let (v, a) = seen(&out);
    let want = [0.0, 1.0, 2.0, 3.25, 4.25, 5.25];
    assert_eq!(v.len(), 6, "{v:?}");
    assert_eq!(a.len(), 6, "{a:?}");
    for i in 0..6 { assert!((v[i] - want[i]).abs() < 0.002, "{v:?}"); assert!((a[i] - want[i]).abs() < 0.004, "{a:?}"); }
    let long = outtake_ff::probe(&out).unwrap().long as f64 / 1e6;
    assert!((long - 6.25).abs() < 0.03, "{long}");
}
#[test]
fn other_rates_and_shapes() {
    let src = at("ntsc.mkv");
    claps(&src, 5, (30_000, 1001));
    let mut p = Project::new("x", 360, 640, Fps::new(24));
    let m = p.add_media(import::look(&src).unwrap());
    p.add_file(m, 0, None, None);
    let g = Gpu::alone().unwrap();
    let out = at("tall.mp4");
    export::run(&g, &p, &order(&out, 360, 640, Fps::new(24)), &Progress::default()).unwrap();
    let i = outtake_ff::probe(&out).unwrap().picture.unwrap();
    assert_eq!((i.w, i.h, i.fps), (360, 640, (24, 1)));
    // Only the sound.
    let mut o = order(&at("s.wav"), 2, 2, Fps::new(24));
    o.kind = Kind::Sound;
    o.range = Some((SEC, 3 * SEC));
    export::run(&g, &p, &o, &Progress::default()).unwrap();
    let mut l = Listener::open(&at("s.wav"), 0).unwrap();
    let mut b = vec![0f32; 48_000 * 6];
    let n = l.read(&mut b).unwrap();
    assert_eq!(n, 96_000);
    let first = b.chunks(2).position(|x| x[0].abs() > 0.08).unwrap();
    assert!(first < 100, "{first}");
    // A GIF.
    let mut o = order(&at("s.gif"), 180, 320, Fps::new(20));
    (o.kind, o.range) = (Kind::Gif, Some((0, 2 * SEC)));
    export::run(&g, &p, &o, &Progress::default()).unwrap();
    let i = outtake_ff::probe(&at("s.gif")).unwrap().picture.unwrap();
    assert_eq!((i.w, i.h), (180, 320));
}
/// The power goes while something is recorded: what is there can be used after all.
#[test]
fn a_recording_that_was_cut_off_is_put_right() {
    let whole = at("whole.mkv");
    claps(&whole, 6, (60, 1));
    let d = std::fs::read(&whole).unwrap();
    let cut = at("cut.mkv");
    // No length and no index, as when nobody came back to finish it.
    std::fs::write(&cut, &d[..d.len() * 3 / 5]).unwrap();
    let m = import::find(&cut).unwrap().media;
    let s = secs(m.long);
    assert!((2.5..4.5).contains(&s), "{s}");
}
#[test]
fn stopping_leaves_nothing_behind() {
    let mut p = Project::new("x", 640, 360, Fps::new(60));
    let id = p.id();
    p.lay(Clip::new(id, What::Shape(outtake_core::Shape::new(Figure::Star)), 0, 60 * SEC), None);
    let g = Gpu::alone().unwrap();
    let out = at("stopped.mp4");
    let mut t = export::Task::start(g, Arc::new(p), order(&out, 640, 360, Fps::new(60)), || {});
    std::thread::sleep(std::time::Duration::from_millis(700));
    t.stop();
    let r = loop { if let Some(r) = t.finished() { break r; } std::thread::sleep(std::time::Duration::from_millis(20)); };
    assert_eq!(r, Err(export::STOPPED.into()));
    assert!(!out.exists() && !out.with_file_name(".stopped.mp4.part").exists());
}
#[test]
fn projects_come_back_also_after_a_crash_and_a_move() {
    let dir = at("one");
    std::fs::create_dir_all(dir.join("clips")).unwrap();
    let src = dir.join("clips/a.mkv");
    claps(&src, 1, (60, 1));
    let mut p = Project::new("move me", 1920, 1080, Fps::new(60));
    let m = p.add_media(import::look(&src).unwrap());
    p.add_file(m, 0, None, None);
    let f = dir.join("move me.outtake");
    store::save(&p, &f).unwrap();
    store::remember(&p, &f);
    assert_eq!(store::recents()[0].name, "move me");
    let new = at("two");
    let _ = std::fs::remove_dir_all(&new);
    std::fs::rename(&dir, &new).unwrap();
    let q = store::open(&new.join("move me.outtake")).unwrap();
    assert!(Path::new(&q.media[0].path).starts_with(&new), "{}", q.media[0].path);
    assert_eq!(q.clips().count(), p.clips().count());
    assert!(store::recents().is_empty());
    // The one that crashed had another number.
    store::put_aside(&p, Some(&f));
    std::fs::rename(store::nook(), store::nook().with_file_name("4194999.json")).unwrap();
    let l = store::lost();
    assert_eq!((l.len(), l[0].project.name.as_str(), l[0].path.as_deref()), (1, "move me", Some(&*f)));
}
#[test]
fn it_runs_in_time() {
    let src = at("p.mkv");
    claps(&src, 3, (60, 1));
    let mut p = Project::new("x", 640, 360, Fps::new(60));
    let m = p.add_media(import::look(&src).unwrap());
    p.add_file(m, 0, None, None);
    let mut pl = Player::new(Arc::new(p));
    // Sleep and audio-device initialization are not exact deadlines on a shared
    // runner. Bracket play() and the position sample with the monotonic wall
    // clock, retaining the original drift allowances instead of treating a late
    // scheduled test thread as an unexpectedly fast playback clock.
    let start = std::time::Instant::now();
    pl.play(SEC / 2, 1.0);
    let t = std::time::Instant::now();
    let mut last = 0;
    while t.elapsed().as_secs_f64() < 1.5 { let x = pl.pos(); assert!(x + SEC / 100 >= last, "back from {last} to {x}"); last = x; std::thread::sleep(std::time::Duration::from_millis(8)); }
    let before = std::time::Instant::now();
    let s = secs(pl.pos()) - 0.5;
    let after = std::time::Instant::now();
    let lo = before.duration_since(t).as_secs_f64() - 0.5;
    let hi = after.duration_since(start).as_secs_f64() + 0.1;
    assert!((lo..=hi).contains(&s), "1x: {s}s outside elapsed interval {lo}..{hi}s");
    pl.stop();
    let a = pl.pos();
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert_eq!(a, pl.pos());
    let start = std::time::Instant::now();
    pl.play(0, 2.0);
    let t = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let before = std::time::Instant::now();
    let s = secs(pl.pos());
    let after = std::time::Instant::now();
    let lo = 2.0 * before.duration_since(t).as_secs_f64() - 0.1;
    let hi = 2.0 * after.duration_since(start).as_secs_f64() + 0.2;
    assert!((lo..=hi).contains(&s), "2x: {s}s outside elapsed interval {lo}..{hi}s");
}
#[test]
fn small_pictures_and_outlines() {
    let src = at("t.mkv");
    claps(&src, 3, (60, 1));
    let mut s = strips::Strips::new(|| {});
    for i in 0..4 { s.ask(strips::Spot { media: 1, at: i * 500_000 }, &src.to_string_lossy(), MediaKind::Film, 0); }
    let t = std::time::Instant::now();
    let mut got = vec![];
    while got.len() < 4 && t.elapsed().as_secs() < 10 { got.extend(s.take()); std::thread::sleep(std::time::Duration::from_millis(10)); }
    assert!(got.len() == 4 && got.iter().all(|g| g.1.as_ref().is_some_and(|p| (p.w, p.h) == (160, 90))));
    println!("4 small pictures in {:?}", t.elapsed());
    let l = strips::outline(&src, 1);
    assert_eq!(l.len(), 300);
    assert!(l[0] > 180 && l[50] == 0 && l[100] > 180, "{:?}", &l[..110]);
}

#[test]
fn stale_editor_save_does_not_overwrite_another_version() {
    let path=at("save-conflict-only/project.outtake");
    let p=Project::new("original",640,360,Fps::new(30));
    store::save(&p,&path).unwrap();
    let (mut stale, stamp)=store::open_checked(&path).unwrap();
    let mut current=p.clone(); current.name="newer edit".into();
    store::save(&current,&path).unwrap();
    stale.name="stale edit".into();
    assert!(store::save_checked(&stale,&path,Some(Some(stamp))).is_err());
    assert_eq!(store::open(&path).unwrap().name,"newer edit");
    assert!(!path.parent().unwrap().read_dir().unwrap().flatten().any(|x| x.file_name().to_string_lossy().starts_with(".outtake-stage-")));
}

#[test]
fn decoder_failure_never_publishes_a_successful_export() {
    let src=at("strict-broken.mkv");claps(&src,1,(30,1));
    let mut p=Project::new("strict",640,360,Fps::new(30));
    let id=p.add_media(import::look(&src).unwrap());p.add_file(id,0,None,None);
    std::fs::write(&src,b"corrupt source after import").unwrap();
    let mut o=order(&at("strict-broken.wav"),640,360,Fps::new(30));o.kind=Kind::Sound;
    let a=export::run_audio(&p,&o,&Progress::default()).unwrap_err();
    assert!(a.contains("Cannot decode"),"{a}");assert!(!o.path.exists());
    let g=Gpu::alone().unwrap();let v=order(&at("strict-broken.mp4"),640,360,Fps::new(30));
    let e=export::run(&g,&p,&v,&Progress::default()).unwrap_err();
    assert!(e.contains("Cannot render")||e.contains("Cannot decode"),"{e}");assert!(!v.path.exists());
    // Destination pre-existence is never an implicit authorization to overwrite.
    std::fs::write(&o.path,b"KEEP ME").unwrap();
    assert!(export::run_audio(&p,&o,&Progress::default()).is_err());assert_eq!(std::fs::read(&o.path).unwrap(),b"KEEP ME");
}

#[test]
fn confirmed_replace_checks_destination_identity() {
    let p=Project::new("replace test",640,360,Fps::new(30));
    let path=at("replace.png");std::fs::write(&path,b"old").unwrap();
    let mut o=order(&path,640,360,Fps::new(30));o.kind=Kind::Picture;
    let stamp=export::output_stamp(&path).unwrap();
    std::fs::write(&path,b"a different file").unwrap();
    let g=Gpu::alone().unwrap();
    let mut t=export::Task::start_replace(g.clone(),Arc::new(p.clone()),o.clone(),Some(stamp),||{});
    assert!(t.join().unwrap().is_err());assert_eq!(std::fs::read(&path).unwrap(),b"a different file");
    let stamp=export::output_stamp(&path).unwrap();
    let mut t=export::Task::start_replace(g,Arc::new(p),o,Some(stamp),||{});
    t.join().unwrap().unwrap();
    assert!(std::fs::read(&path).unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));
}
