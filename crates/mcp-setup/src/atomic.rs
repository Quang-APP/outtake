//! Atomic, review-checked local writes. No file is written during review.
use crate::{Applied,Error,Plan,Result};
use std::{fs,io::{Read,Write},path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering},time::{SystemTime,UNIX_EPOCH}};
const CAP:u64=4*1024*1024;
static SERIAL:AtomicU64=AtomicU64::new(0);
fn problem(e:impl ToString)->Error{Error::detail("Could not safely write the client configuration.",e)}
fn no_links(path:&Path)->Result<()>{
    if !path.is_absolute(){return Err(Error::new("The client configuration path must be absolute."));}
    for p in path.ancestors(){
        match fs::symlink_metadata(p){
            Ok(m) if m.file_type().is_symlink()=>return Err(Error::detail("Linked configuration paths require manual setup.",p.display())),
            Ok(m) if p!=path && !m.is_dir()=>return Err(Error::detail("The configuration parent is not a folder.",p.display())),
            Ok(_)=>{},
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
            Err(e)=>return Err(problem(e)),
        }
    }
    Ok(())
}
pub fn read_config(path:&Path)->Result<Option<Vec<u8>>>{
    no_links(path)?;
    match fs::symlink_metadata(path){
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),
        Err(e)=>return Err(problem(e)),
        Ok(m) if !m.is_file()=>return Err(Error::new("The client configuration is not a regular file.")),
        Ok(m) if m.len()>CAP=>return Err(Error::new("The client configuration is too large for automatic setup.")),
        _=>{}
    }
    let mut options=fs::OpenOptions::new();options.read(true);
    #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;options.custom_flags(libc::O_NOFOLLOW);}
    let file=options.open(path).map_err(problem)?;
    if !file.metadata().map_err(problem)?.is_file(){return Err(Error::new("The client configuration is not a regular file."));}
    let mut data=vec![];file.take(CAP+1).read_to_end(&mut data).map_err(problem)?;
    if data.len() as u64>CAP{return Err(Error::new("The client configuration is too large for automatic setup."));}
    Ok(Some(data))
}
fn ensure_parent(path:&Path)->Result<()>{
    let parent=path.parent().ok_or_else(||problem("No configuration parent"))?;
    no_links(path)?;
    let mut missing=vec![];let mut p=parent;
    while !p.exists(){missing.push(p);p=p.parent().ok_or_else(||problem("No existing ancestor"))?;}
    for p in missing.into_iter().rev(){
        let mut builder=fs::DirBuilder::new();
        #[cfg(unix)]{use std::os::unix::fs::DirBuilderExt;builder.mode(0o700);}
        match builder.create(p){Ok(())=>{},Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},Err(e)=>return Err(problem(e))}
        no_links(path)?;
    }
    Ok(())
}
fn exclusive(path:&Path)->std::io::Result<fs::File>{
    let mut b=fs::OpenOptions::new();b.write(true).create_new(true);
    #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;b.mode(0o600);}
    b.open(path)
}
fn adjacent(path:&Path,kind:&str)->Result<(PathBuf,fs::File)>{
    let parent=path.parent().ok_or_else(||problem("No parent"))?;
    let base=path.file_name().ok_or_else(||problem("No configuration name"))?.to_string_lossy();
    let stamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    for _ in 0..32{
        let serial=SERIAL.fetch_add(1,Ordering::Relaxed);let p=parent.join(format!("{base}.outtake-{kind}-{stamp}-{}-{serial}",std::process::id()));
        match exclusive(&p){Ok(f)=>return Ok((p,f)),Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,Err(e)=>return Err(problem(e))}
    }
    Err(problem("Could not allocate a private neighboring file"))
}
struct Remove(PathBuf);
impl Drop for Remove{fn drop(&mut self){let _=fs::remove_file(&self.0);}}
fn save_backup(path:&Path,bytes:&[u8])->Result<PathBuf>{
    let (back,mut file)=adjacent(path,"backup")?;
    if let Err(e)=file.write_all(bytes).and_then(|()|file.sync_all()){drop(file);let _=fs::remove_file(&back);return Err(problem(e));}
    Ok(back)
}
fn unchanged(path:&Path,original:&Option<Vec<u8>>)->Result<()>{
    if &read_config(path)?!=original{return Err(Error::new("The client configuration changed after review. Review it again."));}
    Ok(())
}
pub(crate) fn apply(plan:Plan)->Result<Applied>{
    // No directory creation until explicit Apply. Recheck both before and after obtaining
    // a process-local lock (other applications do not cooperate; close the AI client first).
    unchanged(&plan.path,&plan.before)?;
    ensure_parent(&plan.path)?;
    let parent=plan.path.parent().unwrap();let base=plan.path.file_name().unwrap().to_string_lossy();
    let lock=parent.join(format!(".{base}.outtake-mcp-lock"));
    let file=exclusive(&lock).map_err(|e|Error::detail("Another configuration write may be in progress. Please retry.",e))?;
    let _lock=Remove(lock);
    drop(file);unchanged(&plan.path,&plan.before)?;
    let (temp,mut file)=adjacent(&plan.path,"new")?;
    let _temp=Remove(temp.clone());
    file.write_all(&plan.after).and_then(|()|file.sync_all()).map_err(problem)?;
    drop(file);
    if plan.before.is_some(){let perm=fs::metadata(&plan.path).map_err(problem)?.permissions();fs::set_permissions(&temp,perm).map_err(problem)?;}
    unchanged(&plan.path,&plan.before)?;
    let backup=plan.before.as_ref().map(|b|save_backup(&plan.path,b)).transpose()?;
    // Not a lock shared with an arbitrary client. Fail closed if a change is observed,
    // and retain the backup if the final replacement fails.
    unchanged(&plan.path,&plan.before)?;
    let result=if plan.before.is_some(){fs::rename(&temp,&plan.path)}else{fs::hard_link(&temp,&plan.path)};
    if let Err(e)=result{
        return Err(Error::detail("Could not safely write the client configuration.",match &backup{Some(p)=>format!("{e}; backup: {}",p.display()),None=>e.to_string()}));
    }
    if read_config(&plan.path)?!=Some(plan.after){
        return Err(Error::detail("The configuration changed during verification. Check it manually.",backup.as_ref().map(|p|p.display().to_string()).unwrap_or_default()));
    }
    #[cfg(unix)]{if let Ok(dir)=fs::File::open(parent){let _=dir.sync_all();}}
    Ok(Applied{path:plan.path,backup,change:plan.change})
}
