//! Projects and settings on the disk. A project is saved to a new file that then takes the place of the old one, so
//! there is always a whole one; what isn't saved yet is kept aside every few seconds.
use outtake_core::Project;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

pub const EXT: &str = "outtake";
fn home() -> PathBuf { std::env::var_os("HOME").map_or(PathBuf::from("."), PathBuf::from) }
fn var(k: &str) -> Option<PathBuf> { std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from) }
/// Settings, recents and what is kept for emergencies.
pub fn data() -> PathBuf { let d = var("OUTTAKE_DATA").unwrap_or_else(|| if cfg!(windows) { var("APPDATA").unwrap_or_else(home).join("Outtake") } else { var("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share")).join("outtake") }); let _ = std::fs::create_dir_all(&d); d }
/// What can be made again at any time.
pub fn cache() -> PathBuf { let d = var("OUTTAKE_DATA").map(|d| d.join("cache")).unwrap_or_else(|| if cfg!(windows) { var("LOCALAPPDATA").unwrap_or_else(home).join("Outtake") } else { var("XDG_CACHE_HOME").unwrap_or_else(|| home().join(".cache")).join("outtake") }); let _ = std::fs::create_dir_all(&d); d }
/// Where films go unless told otherwise.
pub fn videos() -> PathBuf { own("Videos", "XDG_VIDEOS_DIR=") }
pub fn pictures() -> PathBuf { own("Pictures", "XDG_PICTURES_DIR=") }
fn own(plain: &str, key: &str) -> PathBuf {
    if cfg!(windows) { return var("USERPROFILE").unwrap_or_else(home).join(plain); }
    let conf = std::fs::read_to_string(var("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config")).join("user-dirs.dirs")).unwrap_or_default();
    conf.lines().find_map(|l| l.strip_prefix(key)).map(|v| PathBuf::from(v.trim_matches('"').replace("$HOME", &home().to_string_lossy()))).filter(|p| *p != home()).unwrap_or_else(|| home().join(plain))
}
pub fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    let tmp = path.with_extension(format!("{}.new", path.extension().map_or(String::new(), |e| e.to_string_lossy().into())));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(tmp, path)
}
pub fn load<T: DeserializeOwned + Default>(name: &str) -> T { std::fs::read(data().join(name)).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
pub fn keep<T: Serialize>(name: &str, v: &T) { if let Ok(d) = serde_json::to_vec_pretty(v) { let _ = write(&data().join(name), &d); } }

pub fn save(p: &Project, to: &Path) -> Result<(), String> {
    let mut p = p.clone();
    let dir = to.parent().unwrap_or(Path::new("")).to_path_buf();
    for m in &mut p.media { let near = Path::new(&m.path).strip_prefix(&dir).map_or(String::new(), |r| r.to_string_lossy().replace('\\', "/")); if m.near != near { std::sync::Arc::make_mut(m).near = near; } }
    write(to, p.save().as_bytes()).map_err(|e| e.to_string())
}
/// Reads a project and finds its files again, also after the folder was moved.
pub fn open(path: &Path) -> Result<Project, String> {
    let mut p = Project::load(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)?;
    settle(&mut p, path);
    Ok(p)
}
fn settle(p: &mut Project, path: &Path) {
    let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
    for m in &mut p.media {
        if Path::new(&m.path).exists() { continue; }
        let name = m.path.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        let Some(new) = [dir.join(&m.near), dir.join(&name)].into_iter().find(|p| p.is_file()) else { continue };
        let m = std::sync::Arc::make_mut(m);
        m.path = new.to_string_lossy().into();
        if m.take.is_some() { m.take = Some(new.with_extension("notes").to_string_lossy().into()); }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recent { pub path: PathBuf, pub name: String, pub when: u64, #[serde(default)] pub long: i64, #[serde(default)] pub w: u32, #[serde(default)] pub h: u32 }
pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
pub fn recents() -> Vec<Recent> { let mut v: Vec<Recent> = load("recent.json"); v.retain(|r| r.path.exists()); v }
pub fn remember(p: &Project, path: &Path) { let mut v = recents(); v.retain(|r| r.path != path); v.insert(0, Recent { path: path.into(), name: p.name.clone(), when: now(), long: p.end(), w: p.w, h: p.h }); v.truncate(24); keep("recent.json", &v); }
pub fn forget(path: &Path) { let mut v = recents(); v.retain(|r| r.path != path); keep("recent.json", &v); }
/// The small picture shown for a project on the first screen.
pub fn face(path: &Path) -> PathBuf { let d = cache().join("faces"); let _ = std::fs::create_dir_all(&d); d.join(format!("{:016x}.png", hash(&path.to_string_lossy()))) }
pub fn hash(s: &str) -> u64 { s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) }

/// A project as it was when the app went away without saying goodbye.
#[derive(Serialize, Deserialize)]
struct Lost { path: Option<PathBuf>, when: u64, project: Project }
pub struct Saved { pub file: PathBuf, pub path: Option<PathBuf>, pub when: u64, pub project: Project }
fn aside() -> PathBuf { let d = data().join("unsaved"); let _ = std::fs::create_dir_all(&d); d }
/// The place where this running app keeps its unsaved work.
pub fn nook() -> PathBuf { aside().join(format!("{}.json", std::process::id())) }
/// False when it couldn't be written.
pub fn put_aside(p: &Project, path: Option<&Path>) -> bool { serde_json::to_vec(&Lost { path: path.map(Into::into), when: now(), project: p.clone() }).is_ok_and(|d| match write(&nook(), &d) { Ok(()) => true, Err(e) => { outtake_core::diary::line(&format!("unsaved work was not kept: {e}")); false } }) }
pub fn all_good() { let _ = std::fs::remove_file(nook()); }
/// Unsaved work of apps that are not running any more, newest first.
pub fn lost() -> Vec<Saved> {
    let mut v: Vec<Saved> = std::fs::read_dir(aside()).into_iter().flatten().flatten().filter_map(|e| {
        let file = e.path();
        let pid: u32 = file.file_stem()?.to_str()?.parse().ok()?;
        if pid == std::process::id() || alive(pid) { return None; }
        let l: Lost = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
        let mut project = l.project;
        project.heal();
        Some(Saved { file, path: l.path, when: l.when, project })
    }).collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.when));
    v
}
#[cfg(target_os = "linux")]
pub fn alive(pid: u32) -> bool { std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("outtake"))) }
#[cfg(windows)]
pub fn alive(pid: u32) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" { fn OpenProcess(a: u32, i: i32, pid: u32) -> isize; fn GetExitCodeProcess(h: isize, c: *mut u32) -> i32; fn CloseHandle(h: isize) -> i32; fn QueryFullProcessImageNameW(h: isize, f: u32, p: *mut u16, n: *mut u32) -> i32; }
    unsafe {
        let h = OpenProcess(0x1000, 0, pid);
        if h == 0 { return false; }
        let (mut c, mut name, mut n) = (0, [0u16; 512], 512u32);
        let on = GetExitCodeProcess(h, &mut c) != 0 && c == 259 && QueryFullProcessImageNameW(h, 0, name.as_mut_ptr(), &mut n) != 0 && String::from_utf16_lossy(&name[..n as usize]).to_lowercase().contains("outtake");
        CloseHandle(h);
        on
    }
}
#[cfg(not(any(target_os = "linux", windows)))]
pub fn alive(_: u32) -> bool { false }

/// Whether a message of the system means that there is no room left.
pub fn full(e: &str) -> bool { e.contains("No space left") || e.contains("not enough space") || e.contains("os error 28") || e.contains("os error 112") }

/// Free space where a path will be, in bytes.
#[cfg(target_os = "linux")]
pub fn room(p: &Path) -> Option<u64> {
    let mut p = p.to_path_buf();
    while !p.exists() { p = p.parent()?.into(); }
    let c = std::ffi::CString::new(p.to_string_lossy().as_bytes()).ok()?;
    unsafe { let mut s: libc::statvfs = std::mem::zeroed(); (libc::statvfs(c.as_ptr(), &mut s) == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64) }
}
#[cfg(windows)]
pub fn room(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")] unsafe extern "system" { fn GetDiskFreeSpaceExW(p: *const u16, a: *mut u64, b: *mut u64, c: *mut u64) -> i32; }
    let mut p = p.to_path_buf();
    while !p.exists() { p = p.parent()?.into(); }
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let (mut a, mut b, mut c) = (0, 0, 0);
    unsafe { (GetDiskFreeSpaceExW(w.as_ptr(), &mut a, &mut b, &mut c) != 0).then_some(a) }
}
