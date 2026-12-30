use crate::paths::{create_private_dir, publish_new};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const MAX_RESULT: u64 = 8 * 1024 * 1024;
pub struct Job {
    child: Child,
    dir: PathBuf,
    output: Option<(PathBuf, PathBuf)>,
    start: Instant,
    limit: Duration,
    #[cfg(windows)] tree: WindowsJob,
}
impl Job {
    pub fn start(
        parent: &Path,
        request: &Value,
        output: Option<PathBuf>,
        limit: Duration,
    ) -> Result<Self, String> {
        let dir = create_private_dir(parent)?;
        let result = (|| {
            let mut request = request.clone();
            request["__timeout_secs"] = json!(limit.as_secs().max(1));
            let output = output.map(|to| {
                let from = dir.join(to.file_name().unwrap());
                request["output"] = json!(from);
                (from, to)
            });
            fs::write(
                dir.join("request.json"),
                serde_json::to_vec(&request).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            let exe = std::env::current_exe()
                .map_err(|e| e.to_string())?
                .with_file_name(if cfg!(windows) {
                    "outtake-mcp-media.exe"
                } else {
                    "outtake-mcp-media"
                });
            if !exe.is_file() {
                return Err("Media worker not installed; install Outtake with the MCP media component (or build --features media)".into());
            }
            let log = fs::File::create(dir.join("stderr.log")).map_err(|e| e.to_string())?;
            let mut cmd = Command::new(exe);
            cmd.arg(&dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(log);
            // An explicit local-only flag is interpreted by the native FFmpeg input wrapper.
            cmd.env("OUTTAKE_MCP_LOCAL_ONLY", "1")
                .env("OUTTAKE_HEAR_WORK", dir.join("hear"))
                .env_remove("OUTTAKE_LOG");
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                cmd.process_group(0);
                #[cfg(target_os = "linux")]
                {
                    let parent = std::process::id() as i32;
                    // Worker dies if its broker is killed even before normal EOF cleanup.
                    unsafe {
                        cmd.pre_exec(move || {
                            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                                || libc::getppid() != parent
                            {
                                return Err(std::io::Error::other("MCP broker ended"));
                            }
                            Ok(())
                        });
                    }
                }
            }
            #[cfg(windows)] let tree = WindowsJob::new()?;
            #[allow(unused_mut)] let mut child = cmd
                .spawn()
                .map_err(|e| format!("Cannot start media worker: {e}"))?;
            #[cfg(windows)] {
                // Child waits for this gate before it can start FFmpeg/Whisper.
                if let Err(e) = tree.assign(&child).and_then(|()| fs::write(dir.join("windows-start"), b"").map_err(|e|e.to_string())) { let _ = child.kill(); let _ = child.wait(); return Err(e); }
            }
            Ok(Self {
                child,
                dir: dir.clone(),
                output,
                start: Instant::now(),
                limit,
                #[cfg(windows)] tree,
            })
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(dir);
        }
        result
    }
    pub fn poll(&mut self) -> Result<Option<Value>, String> {
        let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? else {
            if self.start.elapsed() > self.limit { self.stop(); return Err("Media worker exceeded time limit".into()); }
            return Ok(None);
        };
        let file = self.dir.join("result.json");
        let result=fs::File::open(file).and_then(|f|{let mut buf=Vec::new();f.take(MAX_RESULT+1).read_to_end(&mut buf)?;Ok(buf)})
            .map_err(|_|format!("Media worker exited {status} before returning a result. Check bundled FFmpeg/GPU dependencies."))?;
        if result.len() as u64 > MAX_RESULT {
            return Err("Media worker response too large".into());
        }
        let mut response: Value = serde_json::from_slice(&result).map_err(|e| e.to_string())?;
        if !status.success() || response["ok"] != true {
            return Err(response["error"]
                .as_str()
                .unwrap_or("Media worker failed")
                .to_string());
        }
        if let Some((from, to)) = &self.output {
            let metadata = fs::metadata(from).map_err(|e| e.to_string())?;
            if !metadata.is_file() || metadata.len() == 0 {
                return Err("Worker returned no render artifact".into());
            }
            publish_new(from, to)?;
            response["path"] = json!(to);
            response["bytes"] = json!(metadata.len());
        }
        Ok(Some(response))
    }
    pub fn progress(&self) -> Value {
        let progress = fs::read(self.dir.join("progress.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .unwrap_or(json!({}));
        json!({"state":"running","elapsed_seconds":self.start.elapsed().as_secs_f64(),"progress":progress})
    }
    pub fn stop(&mut self) {
        #[cfg(windows)] self.tree.terminate();
        #[cfg(unix)]
        {
            // Kill worker's private process group, including any optional transcription helper.
            unsafe {
                libc::kill(-(self.child.id() as i32), libc::SIGKILL);
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() { self.stop(); }
        #[cfg(windows)] self.tree.terminate();
        for _ in 0..5 { if fs::remove_dir_all(&self.dir).is_ok() || !self.dir.exists(){break;} std::thread::sleep(Duration::from_millis(50)); }
    }
}
pub fn direct(_parent: &Path, request: &Value, limit: Duration) -> Result<Value, String> {
    let mut j = Job::start(&std::env::temp_dir(), request, None, limit)?;
    loop {
        if let Some(v) = j.poll()? {
            return Ok(v);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}
pub fn encode_base64(data: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for r in data.chunks(3) {
        let n = (r[0] as u32) << 16
            | (r.get(1).copied().unwrap_or(0) as u32) << 8
            | r.get(2).copied().unwrap_or(0) as u32;
        s.push(A[(n >> 18) as usize] as char);
        s.push(A[((n >> 12) & 63) as usize] as char);
        s.push(if r.len() > 1 {
            A[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        s.push(if r.len() > 2 {
            A[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    s
}

// A non-inheritable Windows job handle owns the whole worker process tree.
// KILL_ON_JOB_CLOSE also covers an abruptly terminated broker.
#[cfg(windows)]
struct WindowsJob(isize);
#[cfg(windows)]
impl WindowsJob {
    fn new() -> Result<Self, String> {
        #[repr(C)]
        struct Basic { per_process: i64, per_job: i64, flags: u32, min_working_set: usize, max_working_set: usize, active_processes: u32, affinity: usize, priority: u32, scheduling: u32 }
        #[repr(C)]
        struct IoCounters { read_ops:u64, write_ops:u64, other_ops:u64, read_bytes:u64, write_bytes:u64, other_bytes:u64 }
        #[repr(C)]
        struct Extended { basic:Basic, io:IoCounters, process_memory:usize, job_memory:usize, peak_process:usize, peak_job:usize }
        #[link(name="kernel32")]
        unsafe extern "system" { fn CreateJobObjectW(attributes:*const std::ffi::c_void, name:*const u16)->isize; fn SetInformationJobObject(job:isize, class:i32, data:*const std::ffi::c_void, len:u32)->i32; }
        let handle=unsafe{CreateJobObjectW(std::ptr::null(),std::ptr::null())};
        if handle==0{return Err(format!("Cannot create media process job: {}",std::io::Error::last_os_error()));}
        let job=Self(handle);
        let mut limits:Extended=unsafe{std::mem::zeroed()};
        limits.basic.flags=0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        if unsafe{SetInformationJobObject(handle,9,(&limits as *const Extended).cast(),std::mem::size_of::<Extended>() as u32)}==0 {return Err(format!("Cannot configure media process job: {}",std::io::Error::last_os_error()));}
        Ok(job)
    }
    fn assign(&self, child:&Child)->Result<(),String>{
        use std::os::windows::io::AsRawHandle;
        #[link(name="kernel32")]
        unsafe extern "system" {fn AssignProcessToJobObject(job:isize,process:isize)->i32;}
        if unsafe{AssignProcessToJobObject(self.0, child.as_raw_handle() as isize)}==0 {Err(format!("Cannot isolate media process tree: {}",std::io::Error::last_os_error()))}else{Ok(())}
    }
    fn terminate(&self){
        #[link(name="kernel32")]
        unsafe extern "system" {fn TerminateJobObject(job:isize,code:u32)->i32;}
        unsafe{TerminateJobObject(self.0,124);}
    }
}
#[cfg(windows)]
impl Drop for WindowsJob{
    fn drop(&mut self){
        #[link(name="kernel32")]
        unsafe extern "system" {fn CloseHandle(handle:isize)->i32;}
        unsafe{CloseHandle(self.0);}
    }
}
