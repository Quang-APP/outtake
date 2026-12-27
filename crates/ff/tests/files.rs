//! Writes films and reads them back.
use outtake_ff::*;
use std::path::PathBuf;

fn at(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("outtake-ff-{}", std::process::id())); keep_log(); std::fs::create_dir_all(&d).unwrap(); d.join(n) }
const FPS: (i32, i32) = (60, 1);
/// Every picture carries its number as a grey value in a big square, and sound is a tone that starts at a known sample.
fn film(p: &std::path::Path, n: i64, kind: Box_, shut: bool) {
    let s = Shape { w: 320, h: 240, fps: FPS, rate: Rate::Look(18), gop: 30, live: false };
    let (mut v, _) = VideoOut::best(Codec::H264, s).unwrap();
    let mut a = SoundOut::open(if kind == Box_::Mkv { Voice::Pcm } else { Voice::Aac(192_000) }).unwrap();
    let mut f = Film::create(p, kind).unwrap();
    let vs = f.picture(&v).unwrap();
    let as_ = f.sound(&a, "Game").unwrap();
    f.begin().unwrap();
    for i in 0..n {
        let mut r = Raw::picture(sys::AV_PIX_FMT_NV12 as i32, 320, 240).unwrap();
        r.plane_mut(0, 240).fill(grey(i));
        r.plane_mut(1, 120).fill(128);
        r.set_pts(i);
        for p in v.send(&r, false).unwrap() { f.write(vs, p).unwrap(); }
        let s: Vec<f32> = (0..800).flat_map(|k| { let t = i * 800 + k; let x = if t < 24_000 { 0.0 } else { (t as f32 * 0.05).sin() * 0.5 }; [x, x] }).collect();
        for p in a.push(&s).unwrap() { f.write(as_, p).unwrap(); }
    }
    if !shut { std::mem::forget(f); return; }
    for p in v.end().unwrap() { f.write(vs, p).unwrap(); }
    for p in a.end().unwrap() { f.write(as_, p).unwrap(); }
    f.finish().unwrap();
}
fn grey(i: i64) -> u8 { 30 + (i * 71 % 199) as u8 }
fn is(f: &Frame, i: i64) -> bool { let (p, s) = f.plane(0); (p[s * 100 + 100] as i64 - grey(i) as i64).abs() <= 3 }

#[test]
fn every_picture_is_where_it_belongs() {
    let p = at("a.mp4");
    film(&p, 180, Box_::Mp4, true);
    let i = probe(&p).unwrap();
    let v = i.picture.unwrap();
    assert_eq!((v.w, v.h, v.fps, v.still), (320, 240, (60, 1), false));
    assert_eq!(i.sound[0].channels, 2);
    let mut r = Reader::open(&p, Want::default()).unwrap();
    let mut n = 0;
    while let Some(f) = r.forward().unwrap() { assert!(is(&f, n), "{n}"); n += 1; }
    assert_eq!(n, 180);
    // Anywhere, in any order.
    for k in [0i64, 90, 91, 92, 10, 179, 60, 59, 58, 150, 3] {
        let f = r.at((k * 1_000_000) / 60 + 2000).unwrap().unwrap();
        assert!(is(&f, k), "{k}");
    }
    assert!(is(&r.at(99_000_000).unwrap().unwrap(), 179));
}
#[test]
fn sound_is_exact_to_the_sample() {
    let p = at("b.mkv");
    film(&p, 120, Box_::Mkv, true);
    let i = probe(&p).unwrap();
    assert_eq!(i.sound[0].name, "Game");
    let mut l = Listener::open(&p, i.sound[0].stream).unwrap();
    let mut all = vec![0.0; 96_000 * 2];
    assert_eq!(l.read(&mut all).unwrap(), 96_000);
    assert!(all[23_999 * 2].abs() < 1e-3 && all[24_020 * 2].abs() > 0.1);
    for s in [0i64, 50_000, 23_990, 24_100, 70_001, 5] {
        l.seek(s).unwrap();
        let mut b = vec![0.0; 2000];
        assert_eq!(l.read(&mut b).unwrap(), 1000);
        let k = s as usize * 2;
        for (x, y) in b.iter().zip(&all[k..k + 2000]) { assert!((x - y).abs() < 1e-4, "at {s}"); }
    }
}
#[test]
fn a_recording_that_was_cut_off_still_opens() {
    let p = at("c.mkv");
    film(&p, 200, Box_::Mkv, false);
    let size = std::fs::metadata(&p).unwrap().len();
    let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
    f.set_len(size - 100).unwrap();
    let count = |p: &std::path::Path| { let mut r = Reader::open(p, Want::default()).unwrap(); let mut n = 0i64; while let Ok(Some(_)) = r.forward() { n += 1; } n };
    let n = count(&p);
    assert!(n > 120, "{n} of 200 left");
    let q = at("c2.mkv");
    rewrite(&p, &q, Box_::Mkv).unwrap();
    assert!((count(&q) - n).abs() <= 2);
    assert!(probe(&q).unwrap().long > 2_000_000);
    assert!(probe(&q).unwrap().picture.unwrap().gop > 0);
}
/// Films from elsewhere: OUTTAKE_FILMS names a folder.
#[test]
fn other_peoples_films() {
    let Some(d) = std::env::var_os("OUTTAKE_FILMS") else { return };
    let mut l: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect();
    l.sort();
    for p in l {
        let i = probe(&p).unwrap();
        println!("{}: {i:?}", p.file_name().unwrap().to_string_lossy());
        if i.picture.is_some() {
            let mut r = Reader::open(&p, Want::default()).unwrap();
            let t = std::time::Instant::now();
            let mut n = 0;
            let mut last = -1;
            while let Some(f) = r.forward().unwrap() { assert!(f.t > last, "{} after {last}", f.t); last = f.t; if n == 0 { println!("   {:?} {}x{} {} {:?} full {}", f.pixels, f.w, f.h, f.matrix, f.curve, f.full); } n += 1; }
            println!("   {n} pictures, {:.0} a second", n as f64 / t.elapsed().as_secs_f64());
            let t = std::time::Instant::now();
            for k in 0..10 { r.at((k * 7 % 10) * i.long / 10).unwrap().unwrap(); }
            println!("   a jump takes {:.1} ms", t.elapsed().as_secs_f64() * 100.0);
        }
        if let Some(s) = i.sound.first() { let mut l = Listener::open(&p, s.stream).unwrap(); let mut b = vec![0.0; 9600]; let mut n = 0; loop { let k = l.read(&mut b).unwrap(); if k == 0 { break; } n += k; } println!("   {:.2} s of sound", n as f64 / 48e3); }
    }
}
