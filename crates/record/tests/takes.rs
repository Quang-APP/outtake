use outtake_core::Take;
use outtake_record::*;
use std::{path::PathBuf, time::{Duration, Instant}};

fn dir(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("outtake-rec-{}-{n}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d }
fn order(d: &PathBuf) -> Order { Order { source: Source::Test(640, 360), folder: d.clone(), game: false, talk: false, mic: None, fps: 30, ..Default::default() } }
fn until(what: &str, f: impl Fn() -> bool) { let t = Instant::now(); while !f() { assert!(t.elapsed().as_secs() < 15, "{what} never came"); std::thread::sleep(Duration::from_millis(10)); } }
fn wait(s: f64) { std::thread::sleep(Duration::from_secs_f64(s)); }

#[test]
fn a_take_has_its_length_its_marks_and_no_pauses() {
    let d = dir("take");
    let r = Recorder::open(order(&d), || {});
    until("ready", || r.state().ready);
    r.tell(Do::Begin);
    until("on", || r.state().on);
    let t = Instant::now();
    wait(1.0);
    r.tell(Do::Mark);
    let mark = t.elapsed().as_secs_f64();
    r.tell(Do::Pause);
    wait(0.7);
    r.tell(Do::Pause);
    wait(1.0);
    r.tell(Do::End);
    until("the file", || !r.state().done.is_empty());
    let f = r.take_done()[0].path.clone();
    let p = outtake_ff::probe(&f).unwrap();
    let pic = p.picture.unwrap();
    assert!((pic.long.max(p.long) as f64 / 1e6 - 2.0).abs() < 0.12, "{}", p.long);
    let t = Take::read(&std::fs::read_to_string(f.with_extension("notes")).unwrap());
    assert_eq!((t.w, t.h), (640, 360));
    assert!((t.marks[0] as f64 / 1e6 - mark).abs() < 0.08, "{:?} {mark}", t.marks);
    assert!(t.path.len() > 20);
    // Every picture is there, one after another.
    let mut v = outtake_ff::Reader::open(&f, Default::default()).unwrap();
    let mut last = -1;
    let mut n = 0;
    while let Some(f) = v.forward().unwrap() { assert!(f.t > last && (last < 0 || f.t - last < 35_000), "{last} {}", f.t); last = f.t; n += 1; }
    assert!((58..=63).contains(&n), "{n}");
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn the_last_moments_can_be_kept() {
    let d = dir("again");
    let r = Recorder::open(Order { again: 2, ..order(&d) }, || {});
    until("ready", || r.state().ready);
    wait(4.5);
    assert!(r.state().kept > 1.9, "{}", r.state().kept);
    r.tell(Do::Again);
    until("the moment", || !r.state().done.is_empty());
    let one = r.take_done().remove(0);
    assert!(one.moment);
    let f = one.path;
    let p = outtake_ff::probe(&f).unwrap();
    assert!((1.9..3.4).contains(&(p.long as f64 / 1e6)), "{}", p.long);
    // It goes on after that.
    r.tell(Do::Again);
    until("another", || !r.state().done.is_empty());
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn closing_while_it_records_keeps_the_file() {
    let d = dir("quit");
    let r = Recorder::open(order(&d), || {});
    until("ready", || r.state().ready);
    r.tell(Do::Begin);
    wait(1.0);
    drop(r);
    let f = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "mkv")).unwrap();
    assert!(outtake_ff::probe(&f).unwrap().long > 700_000);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn rapid_restart_finalizes_each_take() {
    let d=dir("rapid-restart");
    let r=Recorder::open(order(&d),||{});
    until("ready",||r.state().ready);
    r.tell(Do::Begin);until("first started",||r.state().on);
    wait(0.7);
    r.tell(Do::End);r.tell(Do::Begin);
    until("first completed and second began",||!r.state().done.is_empty() && r.state().on);
    wait(0.7);r.tell(Do::End);
    until("two completed",||r.state().done.len()==2);
    let done=r.close();assert_eq!(done.len(),2);assert_ne!(done[0].path,done[1].path);
    for take in done { assert!(outtake_ff::probe(&take.path).unwrap().long>350000); }
    std::fs::remove_dir_all(d).unwrap();
}
