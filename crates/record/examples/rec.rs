//! rec test|ask|screen|window N seconds folder [again]
use outtake_record::*;
fn main() {
    outtake_ff::hush();
    let a: Vec<String> = std::env::args().collect();
    let source = match a[1].as_str() { "test" => Source::Test(2560, 1440), "ask" => Source::Ask(None), "node" => Source::Node(std::fs::read_to_string("/tmp/node").unwrap().trim().parse().unwrap()), "small" => Source::Test(640, 360), "list" => { for p in places() { println!("{p:?}"); } return; } "window" => places().into_iter().find(|p| matches!(p.source, Source::Window(_))).expect("no window").source, _ => Source::Screen(0) };
    let secs: f64 = a[2].parse().unwrap();
    let again = a.get(4).map_or(0, |s| s.parse().unwrap());
    let o = Order { source, folder: a[3].clone().into(), keys: true, again, fps: std::env::var("FPS").ok().and_then(|s| s.parse().ok()).unwrap_or(60), ..Default::default() };
    let r = Recorder::open(o, || {});
    let t = std::time::Instant::now();
    while !r.state().ready { if let Some(e) = r.state().error { println!("error {e}"); for l in run::LOG.lock().unwrap().iter() { println!("  {l}"); } return; } std::thread::sleep(std::time::Duration::from_millis(20)); }
    println!("ready after {:?}", t.elapsed());
    r.tell(Do::Begin);
    let t = std::time::Instant::now();
    while t.elapsed().as_secs_f64() < secs { std::thread::sleep(std::time::Duration::from_millis(500)); }
    let s = r.state();
    println!("{}x{} {} ({}), {} s, {} kB, missed {}, fresh {}, {:?}, kept {:.1} s {} kB, token {}", s.size.0, s.size.1, s.maker, s.way, s.secs, s.bytes / 1000, s.missed, s.fresh, s.levels, s.kept, s.kept_bytes / 1000, s.token.is_some());
    if again > 0 { r.tell(Do::Again); }
    r.tell(Do::Mark);
    r.tell(Do::End);
    std::thread::sleep(std::time::Duration::from_millis(1800));
    println!("{:?}", r.take_done().iter().map(|d| (&d.path, d.moment, d.waves.len())).collect::<Vec<_>>());
    #[cfg(target_os = "linux")]
    {
        let mut u = unsafe { std::mem::zeroed::<libc::rusage>() };
        if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) } == 0 {
            println!("cpu {:.2} s, {} MB", (u.ru_utime.tv_sec + u.ru_stime.tv_sec) as f64 + (u.ru_utime.tv_usec + u.ru_stime.tv_usec) as f64 / 1e6, u.ru_maxrss / 1024);
        }
    }
    #[cfg(not(target_os = "linux"))]
    println!("elapsed {:.2} s (Linux-only CPU/RSS diagnostics unavailable)", t.elapsed().as_secs_f64());
    drop(r);
    for l in run::LOG.lock().unwrap().iter() { println!("  {l}"); }
}
