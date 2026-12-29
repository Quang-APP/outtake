//! One explicit local stdio test. Nothing remains running after completion or cancellation.
use crate::{Error,Result,Spec};
use serde_json::{Value,json};
use std::{io::{Read,Write},process::{Command,Stdio},sync::{Arc,atomic::{AtomicBool,Ordering},mpsc},thread,time::{Duration,Instant}};
const MAX_REPLY:u64=1024*1024;
const TIMEOUT:Duration=Duration::from_secs(6);
#[derive(Clone,Debug)]
pub struct Health{pub version:String,pub tools:usize,pub media_present:bool,pub elapsed_ms:u64}
fn fail(detail:impl ToString)->Error{Error::detail("The MCP server test failed.",detail)}
fn parse_reply(bytes:&[u8],elapsed:u64)->Result<Health>{
    if bytes.len() as u64>MAX_REPLY{return Err(fail("Server response exceeded 1 MiB"))}
    let lines=std::str::from_utf8(bytes).map_err(fail)?;
    let mut replies=std::collections::HashMap::new();
    for line in lines.lines(){
        let r:Value=serde_json::from_str(line).map_err(|_|fail("Unexpected non-JSON on stdout"))?;
        if r["jsonrpc"]!="2.0" {return Err(fail("Unexpected protocol response"))}
        let id=r["id"].as_u64().ok_or_else(||fail("Unexpected response ID"))?;
        if !(1..=3).contains(&id)||replies.insert(id,r).is_some(){return Err(fail("Unexpected or duplicated response"));}
    }
    let init=replies.get(&1).and_then(|r|r.get("result")).ok_or_else(||fail("No initialize response"))?;
    if init["serverInfo"]["name"]!="outtake"||!matches!(init["protocolVersion"].as_str(),Some("2025-11-25"|"2025-06-18"|"2025-03-26"|"2024-11-05")){return Err(fail("Wrong server name or unsupported MCP protocol"));}
    let version=init["serverInfo"]["version"].as_str().ok_or_else(||fail("Missing server version"))?.to_owned();
    let list=replies.get(&2).and_then(|v|v["result"]["tools"].as_array()).ok_or_else(||fail("No tools/list response"))?;
    for expected in ["app_info","project_open","edit_batch","render_start","read_preview"]{
        if !list.iter().any(|v|v["name"]==expected){return Err(fail(format!("Missing tool: {expected}")))}
    }
    let result=replies.get(&3).and_then(|v|v.get("result")).ok_or_else(||fail("No app_info response"))?;
    if result["isError"]==true{return Err(fail("app_info returned an error"));}
    let data=if let Some(v)=result.get("structuredContent"){v.clone()}else{
        let text=result["content"][0]["text"].as_str().ok_or_else(||fail("Missing app_info content"))?;
        serde_json::from_str(text).map_err(|_|fail("Invalid app_info content"))?
    };
    if data["transport"]!="stdio"||data["version"].as_str()!=Some(version.as_str()){return Err(fail("Unexpected app_info or version"))}
    Ok(Health{version,tools:list.len(),media_present:data["native_media_worker_installed"].as_bool().unwrap_or(false),elapsed_ms:elapsed})
}
pub fn health(spec:&Spec,cancel:&AtomicBool)->Result<Health>{
    let start=Instant::now();
    if cancel.load(Ordering::Relaxed){return Err(Error::new("The MCP server test was cancelled."));}
    let mut cmd=Command::new(spec.broker());
    cmd.arg("--root").arg(spec.root()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]{use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
    #[cfg(unix)]{use std::os::unix::process::CommandExt;cmd.process_group(0);}
    let child=cmd.spawn().map_err(fail)?;
    // A guard always reaps our child if anything fails before the normal wait.
    struct Reap(std::process::Child);
    impl Reap { fn stop(&mut self){ #[cfg(unix)] unsafe{libc::kill(-(self.0.id() as i32),libc::SIGKILL);} let _=self.0.kill();let _=self.0.wait(); } }
    impl Drop for Reap{fn drop(&mut self){if self.0.try_wait().ok().flatten().is_none(){self.stop();}}}
    let mut child=Reap(child);
    let mut stdin=child.0.stdin.take().ok_or_else(||fail("Missing stdin pipe"))?;
    let stdout=child.0.stdout.take().ok_or_else(||fail("Missing stdout pipe"))?;
    let (tx,rx)=mpsc::sync_channel(1);
    let reader=thread::Builder::new().name("outtake-mcp-health-read".into()).spawn(move||{
        let mut out=vec![];let r=stdout.take(MAX_REPLY+1).read_to_end(&mut out).map(|_|out);
        let _=tx.send(r);
    }).map_err(fail)?;
    // Write a bounded sequence and close stdin. The test checks that EOF really terminates the server.
    let requests=[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"outtake-setup","version":env!("CARGO_PKG_VERSION")}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"app_info","arguments":{}}}),
    ];
    let written=(||->std::io::Result<()>{for r in requests{serde_json::to_writer(&mut stdin,&r)?;stdin.write_all(b"\n")?;}stdin.flush()})();
    drop(stdin);
    if let Err(e)=written{child.stop();if reader.is_finished(){let _=reader.join();}return Err(fail(e));}
    let status=loop{
        if cancel.load(Ordering::Relaxed)||start.elapsed()>TIMEOUT{
            child.stop();if reader.is_finished(){let _=reader.join();}
            return Err(Error::new(if cancel.load(Ordering::Relaxed){"The MCP server test was cancelled."}else{"The MCP server did not exit within the test timeout."}));
        }
        match child.0.try_wait().map_err(fail)?{
            Some(s)=>break s,
            None=>thread::sleep(Duration::from_millis(15)),
        }
    };
    // The known broker has no children during health. Do not wait forever for a hostile/incompatible
    // executable that leaves a descendant holding stdout open.
    let data=rx.recv_timeout(TIMEOUT.saturating_sub(start.elapsed())).map_err(|_|fail("Server stdout did not close"))?.map_err(fail)?;
    let _=reader.join();
    if !status.success(){return Err(fail(format!("Server exited with {status}")))}
    parse_reply(&data,start.elapsed().as_millis() as u64)
}
pub struct HealthTest{cancel:Arc<AtomicBool>,rx:mpsc::Receiver<Result<Health>>}
impl HealthTest{
    pub fn start(spec:Spec,wake:impl FnOnce()+Send+'static)->Result<Self>{
        let cancel=Arc::new(AtomicBool::new(false));let c=cancel.clone();let(tx,rx)=mpsc::channel();
        thread::Builder::new().name("outtake-mcp-health".into()).spawn(move||{let result=health(&spec,&c);let _=tx.send(result);wake();}).map_err(fail)?;
        Ok(Self{cancel,rx})
    }
    pub fn poll(&self)->Option<Result<Health>>{match self.rx.try_recv(){Ok(v)=>Some(v),Err(mpsc::TryRecvError::Empty)=>None,Err(mpsc::TryRecvError::Disconnected)=>Some(Err(fail("Health test ended unexpectedly")))}}
}
impl Drop for HealthTest{fn drop(&mut self){self.cancel.store(true,Ordering::Relaxed);}}
