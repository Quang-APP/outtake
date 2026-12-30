use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static SERIAL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
pub struct Scope {
    roots: Vec<PathBuf>,
}
impl Scope {
    pub fn new(roots: Vec<PathBuf>) -> Result<Self, String> {
        let roots = roots
            .into_iter()
            .map(|p| {
                p.canonicalize()
                    .map_err(|e| format!("Cannot open root {}: {e}", p.display()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if roots.iter().any(|p| !p.is_dir()) {
            return Err("Roots must be directories".into());
        }
        Ok(Self { roots })
    }
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }
    fn contains(&self, p: &Path) -> Result<PathBuf, String> {
        if self.roots.iter().any(|r| p.starts_with(r)) {
            Ok(p.into())
        } else {
            Err(format!("Path is outside configured roots: {}", p.display()))
        }
    }
    pub fn existing(&self, p: impl AsRef<Path>) -> Result<PathBuf, String> {
        let p = self.absolute(p.as_ref())?;
        let p = p
            .canonicalize()
            .map_err(|e| format!("Cannot open {}: {e}", p.display()))?;
        let p = self.contains(&p)?;
        if !p.is_file() {
            return Err(format!("Not a regular file: {}", p.display()));
        }
        Ok(p)
    }
    pub fn destination(&self, p: impl AsRef<Path>) -> Result<PathBuf, String> {
        let p = self.absolute(p.as_ref())?;
        let name = p.file_name().ok_or("Destination needs a file name")?;
        let parent = p
            .parent()
            .ok_or("Destination needs a parent directory")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !parent.is_dir() {
            return Err("Destination parent must be an existing directory".into());
        }
        let p = self.contains(&parent)?.join(name);
        if fs::symlink_metadata(&p).is_ok() {
            return Err(format!(
                "Destination already exists; choose a new filename: {}",
                p.display()
            ));
        }
        Ok(p)
    }
    fn absolute(&self, p: &Path) -> Result<PathBuf, String> {
        if p.is_absolute() {
            Ok(p.into())
        } else if self.roots.len() == 1 {
            Ok(self.roots[0].join(p))
        } else {
            Err("Use an absolute path with multiple roots".into())
        }
    }
}
pub fn project_path(p: &Path) -> Result<(), String> {
    if p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("outtake"))
    {
        Ok(())
    } else {
        Err("Native project path must end in .outtake".into())
    }
}
pub fn create_private_dir(parent: &Path) -> Result<PathBuf, String> {
    for _ in 0..32 {
        let n = SERIAL.fetch_add(1, Ordering::Relaxed);
        let d = parent.join(format!(".outtake-mcp-{}-{n}", std::process::id()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&d) {
            Ok(()) => return Ok(d),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Could not reserve a temporary directory".into())
}
pub fn publish_new(tmp: &Path, to: &Path) -> Result<(), String> {
    // Atomic no-replace moves where available, safe hard-link fallback.
    // Staging always lives next to the destination on the same filesystem.
    #[cfg(target_os="linux")] {
        use std::os::unix::ffi::OsStrExt;
        let a=std::ffi::CString::new(tmp.as_os_str().as_bytes()).map_err(|e|e.to_string())?;
        let b=std::ffi::CString::new(to.as_os_str().as_bytes()).map_err(|e|e.to_string())?;
        let r=unsafe{libc::renameat2(libc::AT_FDCWD,a.as_ptr(),libc::AT_FDCWD,b.as_ptr(),libc::RENAME_NOREPLACE)};
        if r==0{return Ok(())}
        let e=std::io::Error::last_os_error();
        if !matches!(e.raw_os_error(),Some(libc::ENOSYS|libc::EINVAL|libc::EOPNOTSUPP)){return Err(format!("Cannot publish without overwriting: {e}"))}
    }
    #[cfg(windows)] {
        use std::os::windows::ffi::OsStrExt;
        #[link(name="kernel32")] unsafe extern "system" {fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32;}
        let a:Vec<_>=tmp.as_os_str().encode_wide().chain([0]).collect();
        let b:Vec<_>=to.as_os_str().encode_wide().chain([0]).collect();
        if unsafe{MoveFileExW(a.as_ptr(),b.as_ptr(),8)}!=0{return Ok(())}else{return Err(format!("Cannot publish without overwriting: {}",std::io::Error::last_os_error()))}
    }
    #[cfg(not(windows))] fs::hard_link(tmp, to).map_err(|e| format!("Cannot publish without overwriting: {e}"))
}
pub fn save_new(to: &Path, data: &[u8]) -> Result<(), String> {
    let dir = create_private_dir(to.parent().ok_or("No parent directory")?)?;
    let tmp = dir.join("project");
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        f.write_all(data).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        publish_new(&tmp, to)
    })();
    let _ = fs::remove_dir_all(dir);
    result
}
