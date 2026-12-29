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
            let child = cmd
                .spawn()
                .map_err(|e| format!("Cannot start media worker: {e}"))?;
            Ok(Self {
                child,
                dir: dir.clone(),
                output,
                start: Instant::now(),
                limit,
            })
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(dir);
        }
        result
    }
    pub fn poll(&mut self) -> Result<Option<Value>, String> {
        if self.start.elapsed() > self.limit {
            self.stop();
            return Err("Media worker exceeded time limit".into());
        }
        let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? else {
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
        if self.child.try_wait().ok().flatten().is_none() {
            self.stop();
        }
        let _ = fs::remove_dir_all(&self.dir);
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
