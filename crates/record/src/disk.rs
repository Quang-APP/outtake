//! How much room is left, and names for new files.
use std::path::{Path, PathBuf};

#[cfg(unix)]
pub fn room(p: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.ancestors().find(|a| a.exists())?.as_os_str().as_bytes()).ok()?;
    unsafe { let mut s: libc::statvfs = std::mem::zeroed(); (libc::statvfs(c.as_ptr(), &mut s) == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64) }
}
#[cfg(windows)]
pub fn room(p: &Path) -> Option<u64> {
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};
    let d = p.ancestors().find(|a| a.exists())?;
    let mut n = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(d.as_os_str()), Some(&mut n), None, None).ok()?; }
    Some(n)
}
/// The local time as numbers: year, month, day, hour, minute, second.
#[cfg(unix)]
pub fn clock() -> [i32; 6] { unsafe { let t = libc::time(std::ptr::null_mut()); let mut m: libc::tm = std::mem::zeroed(); libc::localtime_r(&t, &mut m); [m.tm_year + 1900, m.tm_mon + 1, m.tm_mday, m.tm_hour, m.tm_min, m.tm_sec] } }
#[cfg(windows)]
pub fn clock() -> [i32; 6] { let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }; [t.wYear as i32, t.wMonth as i32, t.wDay as i32, t.wHour as i32, t.wMinute as i32, t.wSecond as i32] }
/// Such as "2026-12-27 20.15.03", with a word in front.
pub fn fresh(dir: &Path, word: &str) -> PathBuf {
    let [y, mo, d, h, mi, s] = clock();
    let name = format!("{word} {y}-{mo:02}-{d:02} {h:02}.{mi:02}.{s:02}");
    let f = dir.join(format!("{name}.mkv"));
    if !f.exists() { return f; }
    (2..).map(|n| dir.join(format!("{name} {n}.mkv"))).find(|f| !f.exists()).unwrap()
}
