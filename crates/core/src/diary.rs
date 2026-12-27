//! What happened while the app ran, kept in a small text file, so that a fault can be told instead of guessed at.
//! Nothing of it ever leaves the computer by itself.
use std::{fs::{File, OpenOptions}, io::Write, path::{Path, PathBuf}, sync::{Mutex, OnceLock, atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed}}, time::{SystemTime, UNIX_EPOCH}};

struct Diary { dir: PathBuf, who: String, book: Mutex<File>, facts: Mutex<Vec<(&'static str, String)>> }
static DIARY: OnceLock<Diary> = OnceLock::new();
static FAULTS: AtomicUsize = AtomicUsize::new(0);
static LINES: AtomicU32 = AtomicU32::new(0);
type Wake = Box<dyn Fn() + Send + Sync>;
static WAKE: OnceLock<Wake> = OnceLock::new();

/// Year, month, day, hour, minute, second, by the clock of the world.
fn clock() -> String {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (d, r) = ((s / 86400) as i64, s % 86400);
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{day:02} {:02}:{:02}:{:02}Z", yoe + era * 400 + (m <= 2) as i64, r / 3600, r / 60 % 60, r % 60)
}
/// Begins to keep the diary for this program and to watch for faults.
pub fn open(dir: &Path, who: &str, version: &str) {
    let _ = std::fs::create_dir_all(dir.join("running"));
    let book = dir.join("diary.txt");
    if std::fs::metadata(&book).is_ok_and(|m| m.len() > 600_000) { let _ = std::fs::rename(&book, dir.join("diary-old.txt")); }
    let Ok(f) = OpenOptions::new().create(true).append(true).open(&book) else { return };
    let new = DIARY.set(Diary { dir: dir.into(), who: who.into(), book: Mutex::new(f), facts: Mutex::new(vec![("App", format!("{who} {version}")), ("System", system())]) }).is_ok();
    if !new { return; }
    line(&format!("started, version {version}, {}", system()));
    std::panic::set_hook(Box::new(|i| {
        let what = i.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| i.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let at = i.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let t = std::thread::current();
        let s = format!("fault in \"{}\" at {at}: {what}", t.name().unwrap_or("a helper"));
        eprintln!("{s}");
        if t.name() == Some("main") { mark(&s); }
        fault(&s);
    }));
    catch::open(&marker(std::process::id()));
}
fn marker(pid: u32) -> PathBuf { DIARY.get().map(|d| d.dir.join("running").join(pid.to_string())).unwrap_or_default() }
/// Something that broke the whole program: kept for the next start.
fn mark(s: &str) { if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(marker(std::process::id())) { let _ = writeln!(f, "{s}"); } }
pub fn wake(f: impl Fn() + Send + Sync + 'static) { let _ = WAKE.set(Box::new(f)); }
/// A quiet note.
pub fn line(s: &str) {
    if std::env::var_os("OUTTAKE_LOG").is_some() { eprintln!("{s}"); }
    let Some(d) = DIARY.get() else { return };
    // Something that goes wrong sixty times a second must not fill the disk.
    if LINES.fetch_add(1, Relaxed) > 4000 { return; }
    if let Ok(mut f) = d.book.lock() { let _ = writeln!(f, "{} {}[{}] {}", clock(), d.who, std::process::id(), s.replace('\n', "\n    ")); }
}
/// Something went wrong inside, though the program goes on.
pub fn fault(s: &str) { line(s); FAULTS.fetch_add(1, Relaxed); if let Some(w) = WAKE.get() { w(); } }
/// How many faults there were since the last time somebody asked.
pub fn faults() -> usize { FAULTS.swap(0, Relaxed) }
/// Something about this computer that belongs into a report.
pub fn fact(name: &'static str, s: impl Into<String>) { let s = s.into(); line(&format!("{name}: {s}")); if let Some(d) = DIARY.get() && let Ok(mut l) = d.facts.lock() { l.retain(|x| x.0 != name); l.push((name, s)); } }
/// The program ends the way it should.
pub fn close() { line("ended"); catch::close(); let _ = std::fs::remove_file(marker(std::process::id())); }
/// Faults that ended the program before, each told only once.
pub fn before(alive: &dyn Fn(u32) -> bool) -> Vec<String> {
    let Some(d) = DIARY.get() else { return vec![] };
    let mut out = vec![];
    for e in std::fs::read_dir(d.dir.join("running")).into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        if pid == std::process::id() || alive(pid) { continue; }
        let s = std::fs::read(e.path()).map(|b| String::from_utf8_lossy(&b).trim().to_string()).unwrap_or_default();
        let _ = std::fs::remove_file(e.path());
        line(&if s.is_empty() { format!("{pid} was ended from outside") } else { format!("{pid} broke off: {s}") });
        if !s.is_empty() { out.push(s); }
    }
    out
}
/// Everything somebody needs to find a fault, without the name of who sits here.
pub fn report() -> String {
    let Some(d) = DIARY.get() else { return String::new() };
    let mut s = String::new();
    for (n, v) in d.facts.lock().unwrap_or_else(|e| e.into_inner()).iter() { s += &format!("{n}: {v}\n"); }
    let all = std::fs::read(d.dir.join("diary.txt")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let l: Vec<&str> = all.lines().collect();
    s += "\n";
    s += &l[l.len().saturating_sub(120)..].join("\n");
    s.push('\n');
    hide(s)
}
fn hide(mut s: String) -> String {
    for v in ["HOME", "USERPROFILE"] { if let Ok(h) = std::env::var(v) && h.len() > 3 { s = s.replace(&h, "~"); if h.contains('\\') { s = s.replace(&h.replace('\\', "/"), "~"); } } }
    for v in ["USER", "USERNAME"] { if let Ok(u) = std::env::var(v) && u.len() > 2 && u != "root" { for (a, b) in [("/", "/"), ("\\", "\\")] { s = s.replace(&format!("{a}{u}{b}"), &format!("{a}…{b}")); } } }
    s
}

#[cfg(target_os = "linux")]
fn system() -> String {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("Linux").trim_matches('"').to_string();
    let v = |n: &str| std::env::var(n).unwrap_or_default();
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    format!("{name}, kernel {}, {} {}", kernel.trim(), v("XDG_CURRENT_DESKTOP"), v("XDG_SESSION_TYPE"))
}
#[cfg(windows)]
fn system() -> String {
    #[repr(C)]
    struct Info { size: u32, major: u32, minor: u32, build: u32, platform: u32, pack: [u16; 128] }
    #[link(name = "ntdll")]
    unsafe extern "system" { fn RtlGetVersion(i: *mut Info) -> i32; }
    let mut i = Info { size: size_of::<Info>() as u32, major: 0, minor: 0, build: 0, platform: 0, pack: [0; 128] };
    unsafe { RtlGetVersion(&mut i) };
    format!("Windows {}.{} build {}", i.major, i.minor, i.build)
}
#[cfg(not(any(target_os = "linux", windows)))]
fn system() -> String { std::env::consts::OS.into() }

/// Faults below Rust, in a driver for example: written down in the last moment, then the program ends as it would have.
#[cfg(target_os = "linux")]
mod catch {
    use std::{ffi::{c_int, c_void}, os::fd::IntoRawFd, sync::atomic::{AtomicI32, Ordering::Relaxed}};
    static FD: AtomicI32 = AtomicI32::new(-1);
    unsafe extern "C" {
        fn signal(n: c_int, f: usize) -> usize;
        fn raise(n: c_int) -> c_int;
        fn write(fd: c_int, p: *const c_void, n: usize) -> isize;
        fn backtrace(p: *mut *mut c_void, n: c_int) -> c_int;
        fn backtrace_symbols_fd(p: *const *mut c_void, n: c_int, fd: c_int);
    }
    extern "C" fn hit(n: c_int) {
        let fd = FD.load(Relaxed);
        let mut s = *b"broke off with signal 00 at\n";
        s[22] = b'0' + (n / 10) as u8;
        s[23] = b'0' + (n % 10) as u8;
        unsafe {
            signal(n, 0);
            write(fd, s.as_ptr().cast(), s.len());
            let mut p = [std::ptr::null_mut(); 24];
            let k = backtrace(p.as_mut_ptr(), 24);
            backtrace_symbols_fd(p.as_ptr(), k, fd);
            raise(n);
        }
    }
    pub fn open(file: &std::path::Path) {
        let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(file) else { return };
        FD.store(f.into_raw_fd(), Relaxed);
        // The first call loads a library, which must not happen in the last moment.
        unsafe { let mut p = [std::ptr::null_mut(); 2]; backtrace(p.as_mut_ptr(), 2); }
        for n in [4, 6, 7, 8, 11] { unsafe { signal(n, hit as *const () as usize); } }
    }
    pub fn close() { for n in [4, 6, 7, 8, 11] { unsafe { signal(n, 0); } } }
}
#[cfg(windows)]
mod catch {
    use std::{ffi::c_void, io::Write, sync::OnceLock, path::PathBuf};
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    #[repr(C)]
    struct Record { code: u32, flags: u32, next: *mut c_void, at: *mut c_void }
    #[repr(C)]
    struct Pointers { record: *const Record, context: *mut c_void }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(f: Option<unsafe extern "system" fn(*const Pointers) -> i32>) -> *mut c_void;
        fn GetModuleHandleExW(flags: u32, at: *const c_void, out: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(m: *mut c_void, p: *mut u16, n: u32) -> u32;
    }
    unsafe extern "system" fn hit(p: *const Pointers) -> i32 {
        unsafe {
            let r = &*(*p).record;
            let mut m = std::ptr::null_mut();
            let mut name = [0u16; 260];
            let n = if GetModuleHandleExW(6, r.at, &mut m) != 0 { GetModuleFileNameW(m, name.as_mut_ptr(), 260) } else { 0 };
            let name = String::from_utf16_lossy(&name[..n as usize]);
            if let Some(f) = FILE.get() && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(f, "broke off with {:08x} at {} + {:x}", r.code, name.rsplit('\\').next().unwrap_or(""), (r.at as usize).wrapping_sub(m as usize)); }
        }
        0
    }
    pub fn open(file: &std::path::Path) { let _ = std::fs::File::create(file); let _ = FILE.set(file.into()); unsafe { SetUnhandledExceptionFilter(Some(hit)); } }
    pub fn close() { unsafe { SetUnhandledExceptionFilter(None); } }
}
#[cfg(not(any(target_os = "linux", windows)))]
mod catch { pub fn open(_: &std::path::Path) {} pub fn close() {} }

#[cfg(test)]
mod tests {
    #[test]
    fn the_clock_reads_like_a_date() { let s = super::clock(); assert!(s.starts_with("20") && s.len() == 20 && s.ends_with('Z'), "{s}"); }
    #[test]
    fn nobody_is_named() { let h = std::env::var("HOME").unwrap_or_default(); if h.len() > 3 { assert!(!super::hide(format!("open {h}/x.mkv")).contains(&h)); } }
}
