//! Projects and settings on the disk. A project is saved to a new file that then takes the place of the old one, so
//! there is always a whole one; what isn't saved yet is kept aside every few seconds.
use outtake_core::Project;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};

pub const EXT: &str = "outtake";
fn home() -> PathBuf {
    #[allow(deprecated)]
    var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).or_else(|| std::env::home_dir().filter(|p| p.is_absolute())).unwrap_or_else(|| PathBuf::from("."))
}
fn absolute(v: Option<std::ffi::OsString>) -> Option<PathBuf> { v.map(PathBuf::from).filter(|p| p.is_absolute()) }
fn var(k: &str) -> Option<PathBuf> { absolute(std::env::var_os(k)) }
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
/// Job-owned staging directory on the same filesystem as the destination.
pub(crate) struct Staging { dir: PathBuf, pub file: PathBuf }
impl Staging {
    pub fn new(path: &Path) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let name = path.file_name().ok_or(std::io::Error::other("Destination needs a filename"))?;
        std::fs::create_dir_all(parent)?;
        for _ in 0..64 {
            let dir = parent.join(format!(".outtake-stage-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)] { use std::os::unix::fs::DirBuilderExt; builder.mode(0o700); }
            match builder.create(&dir) {
                Ok(()) => return Ok(Self { file: dir.join(name), dir }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::other("Could not reserve an output staging directory"))
    }
    fn sync_staged(&self) -> std::io::Result<()> {
        // Windows FlushFileBuffers requires GENERIC_WRITE. File::open is
        // read-only even for our own freshly rendered file. Open only this
        // private staging file without creating or truncating it, keep the
        // durability check, and close the handle before the atomic move.
        std::fs::OpenOptions::new().write(true).open(&self.file)?.sync_all()
    }
    pub fn publish_new(&self, path: &Path) -> std::io::Result<()> {
        self.sync_staged()?;
        // Publish atomically without replacing another job or user file.
        // Same-filesystem staging makes this possible.
        publish_new(&self.file, path)?;
        sync_parent(path)
    }
    pub fn replace(&self, path:&Path)->std::io::Result<()> { self.sync_staged()?; std::fs::rename(&self.file,path)?; sync_parent(path) }
}
impl Drop for Staging { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }
// Use an atomic no-replace rename on platforms that support it. This also
// works for many removable filesystems that cannot create hardlinks.
fn publish_new(from:&Path,to:&Path)->std::io::Result<()>{
    #[cfg(target_os="linux")] {
        use std::os::unix::ffi::OsStrExt;
        let a=std::ffi::CString::new(from.as_os_str().as_bytes())?;
        let b=std::ffi::CString::new(to.as_os_str().as_bytes())?;
        let r=unsafe{libc::renameat2(libc::AT_FDCWD,a.as_ptr(),libc::AT_FDCWD,b.as_ptr(),libc::RENAME_NOREPLACE)};
        if r==0{return Ok(())}
        let e=std::io::Error::last_os_error();
        if !matches!(e.raw_os_error(),Some(libc::ENOSYS|libc::EINVAL|libc::EOPNOTSUPP)){return Err(e)}
    }
    #[cfg(windows)] {
        use std::os::windows::ffi::OsStrExt;
        #[link(name="kernel32")] unsafe extern "system" {fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32;}
        let a:Vec<_>=from.as_os_str().encode_wide().chain([0]).collect();
        let b:Vec<_>=to.as_os_str().encode_wide().chain([0]).collect();
        if unsafe{MoveFileExW(a.as_ptr(),b.as_ptr(),8)}!=0{return Ok(())}else{return Err(std::io::Error::last_os_error())}
    }
    #[cfg(not(windows))] std::fs::hard_link(from,to)
}
fn sync_parent(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)] { let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")); std::fs::File::open(dir)?.sync_all()?; }
    #[cfg(not(unix))] let _ = path;
    Ok(())
}
pub fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = Staging::new(path)?;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp.file)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp.file, path)?;
    sync_parent(path)
}
pub fn fingerprint(path: &Path) -> Option<u64> { std::fs::read(path).ok().map(|bytes| hash_bytes(&bytes)) }
fn hash_bytes(bytes: &[u8]) -> u64 { bytes.iter().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)) }

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T { std::fs::read(data().join(name)).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
pub fn keep<T: Serialize>(name: &str, v: &T) { if let Ok(d) = serde_json::to_vec_pretty(v) { let _ = write(&data().join(name), &d); } }

pub fn save(p: &Project, to: &Path) -> Result<(), String> { save_checked(p, to, None).map(|_| ()) }
/// Save an existing project only if its on-disk revision is still the one we opened.
pub fn save_checked(p: &Project, to: &Path, expected: Option<Option<u64>>) -> Result<u64, String> {
    let parent = to.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let lockpath = parent.join(format!(".{}.lock", to.file_name().ok_or("Invalid project filename")?.to_string_lossy()));
    let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(lockpath).map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|_| "Another Outtake is saving this project; try again".to_string())?;
    if let Some(expected) = expected && fingerprint(to) != expected { return Err("Project changed on disk; Save As a new copy to protect both versions".into()); }
    let mut p = p.clone();
    let dir = to.parent().unwrap_or(Path::new("")).to_path_buf();
    for m in &mut p.media { let near = Path::new(&m.path).strip_prefix(&dir).map_or(String::new(), |r| r.to_string_lossy().replace('\\', "/")); if m.near != near { std::sync::Arc::make_mut(m).near = near; } }
    let data = serde_json::to_vec_pretty(&p).map_err(|e| e.to_string())?;
    write(to, &data).map_err(|e| e.to_string())?;
    Ok(hash_bytes(&data))
}
/// Reads a project and finds its files again, also after the folder was moved.
pub fn open(path: &Path) -> Result<Project, String> { open_checked(path).map(|(p, _)| p) }
pub fn open_checked(path: &Path) -> Result<(Project, u64), String> {
    let data = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut p = Project::load(&data)?;
    settle(&mut p, path);
    Ok((p, hash_bytes(data.as_bytes())))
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

#[cfg(test)]
mod path_tests {
    use super::*;
    #[test] fn staging_durable_publish_and_replace() {
        let fresh = std::env::temp_dir().join(format!("outtake-stage-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&fresh).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(fresh.clone());
        let destination = fresh.join("render.png");
        let first = Staging::new(&destination).unwrap();
        std::fs::write(&first.file, b"first complete render").unwrap();
        #[cfg(windows)] {
            // The old publishing code used exactly this read-only handle.
            let e = std::fs::File::open(&first.file).unwrap().sync_all().unwrap_err();
            assert_eq!(e.raw_os_error(), Some(5), "{e}");
            println!("Windows regression reproduced: read-only FlushFileBuffers returned {e}");
        }
        first.publish_new(&destination).unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"first complete render");
        let first_dir = first.dir.clone();
        drop(first);
        assert!(!first_dir.exists());

        let second = Staging::new(&destination).unwrap();
        std::fs::write(&second.file, b"second complete render").unwrap();
        assert!(second.publish_new(&destination).is_err(), "must not overwrite an existing output");
        assert_eq!(std::fs::read(&destination).unwrap(), b"first complete render");
        assert_eq!(std::fs::read(&second.file).unwrap(), b"second complete render");
        second.replace(&destination).unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"second complete render");
        let second_dir = second.dir.clone();
        drop(second);
        assert!(!second_dir.exists());
    }
    #[test] fn only_absolute_environment_directories_are_accepted() {
        assert!(absolute(None).is_none());
        assert!(absolute(Some("".into())).is_none());
        assert!(absolute(Some("relative".into())).is_none());
        assert!(absolute(Some("../relative".into())).is_none());
        assert_eq!(absolute(Some(std::env::temp_dir().into_os_string())),Some(std::env::temp_dir()));
    }
}
