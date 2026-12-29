use outtake_mcp_setup::{Client, Change, Spec, Review, review, shell_quote, health};
use serde_json::Value;
use std::{fs,path::{Path,PathBuf},sync::atomic::{AtomicBool,AtomicU64,Ordering},time::{Instant,Duration}};
static N:AtomicU64=AtomicU64::new(0);
struct Fixture{dir:PathBuf, broker:PathBuf, root:PathBuf}
impl Fixture {
    fn new()->Self{
        let dir=std::env::temp_dir().join(format!("outtake-mcp-test-{}-{}",std::process::id(),N.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir(&dir).unwrap();
        let root=dir.join("Dự án O'Brien");fs::create_dir(&root).unwrap();
        let broker=dir.join(if cfg!(windows){"outtake-mcp.exe"}else{"outtake-mcp"});
        fs::write(&broker,b"fixture").unwrap();
        #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;fs::set_permissions(&broker,fs::Permissions::from_mode(0o700)).unwrap();}
        Self{dir,broker,root}
    }
    fn spec(&self)->Spec{Spec::new(&self.broker,&self.root).unwrap()}
    fn path(&self,client:Client)->PathBuf{self.dir.join(if client.is_toml(){"config.toml"}else{"mcp.json"})}
}
impl Drop for Fixture{fn drop(&mut self){let _=fs::remove_dir_all(&self.dir);}}
fn plan(r:Review)->outtake_mcp_setup::Plan{match r{Review::Ready(p)=>p,_=>panic!("expected change")}}
#[test]
fn exact_client_configs_and_quotes(){
    let f=Fixture::new();let s=f.spec();
    for client in Client::ALL{
        let snippet=s.config(client);
        if client.is_toml(){
            let doc:toml_edit::DocumentMut=snippet.parse().unwrap();
            assert_eq!(doc["mcp_servers"]["outtake"]["command"].as_str(),Some(s.command()));
            let a=doc["mcp_servers"]["outtake"]["args"].as_array().unwrap();assert_eq!(a.get(1).unwrap().as_str(),Some(s.root_text()));
        }else{
            let v:Value=serde_json::from_str(&snippet).unwrap();
            let v=&v["mcpServers"]["outtake"];
            assert_eq!(v["command"],s.command());assert_eq!(v["args"][0],"--root");assert_eq!(v["args"][1],s.root_text());
            if client==Client::Copilot{assert_eq!(v["type"],"stdio");assert_eq!(v["tools"][0],"*");}
        }
        assert!(s.command_line(client).contains("Dự án"));
    }
    assert_eq!(shell_quote("O'Brien",false),"'O'\\''Brien'");
    assert_eq!(shell_quote("O'Brien",true),"'O''Brien'");
}
#[test]
fn creates_only_after_review_and_does_not_replace_existing(){
    let f=Fixture::new();let s=f.spec();let path=f.dir.join("new").join("config.toml");
    let p=plan(review(Client::Codex,&path,&s).unwrap());
    assert_eq!(p.change,Change::Create);assert!(!path.parent().unwrap().exists());
    let a=p.apply().unwrap();assert_eq!(a.path,path);assert!(a.backup.is_none());
    assert!(matches!(review(Client::Codex,&path,&s).unwrap(),Review::Already{..}));
    let other=f.dir.join("other.json"); let p=plan(review(Client::Cursor,&other,&s).unwrap());
    fs::write(&other,b"{}").unwrap();assert!(p.apply().is_err());assert_eq!(fs::read(&other).unwrap(),b"{}");
}
#[test]
fn preserves_toml_comments_and_unrelated_settings_with_backup(){
    let f=Fixture::new();let s=f.spec();let path=f.path(Client::Codex);
    let original=b"# user's settings\nmodel = 'fixture' # preserve\n\n[mcp_servers.other]\ncommand = 'other'\nargs = ['--one']\n";
    fs::write(&path,original).unwrap();
    let p=plan(review(Client::Codex,&path,&s).unwrap());assert_eq!(p.change,Change::Add);
    assert_eq!(fs::read(&path).unwrap(),original);
    let a=p.apply().unwrap();let backup=a.backup.unwrap();assert_eq!(fs::read(&backup).unwrap(),original);
    #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;assert_eq!(fs::metadata(backup).unwrap().permissions().mode() & 0o777,0o600);}
    let now=fs::read_to_string(&path).unwrap();assert!(now.contains("model = 'fixture' # preserve"));assert!(now.contains("args = ['--one']"));
    let doc:toml_edit::DocumentMut=now.parse().unwrap();assert_eq!(doc["mcp_servers"]["outtake"]["command"].as_str(),Some(s.command()));
}
#[test]
fn json_merge_preserves_original_bytes_and_recognized_update_options(){
    for client in [Client::ClaudeDesktop,Client::Cursor,Client::Copilot]{
        let f=Fixture::new();let s=f.spec();let path=f.path(client);
        let original=r#"{ "theme" : "dark", "mcpServers" : { "other" : { "command" : "keep", "args" : [] } }, "extra" : 9 }"#;
        fs::write(&path,original).unwrap();
        let a=plan(review(client,&path,&s).unwrap()).apply().unwrap();assert_eq!(fs::read_to_string(a.backup.unwrap()).unwrap(),original);
        let now=fs::read_to_string(&path).unwrap();assert!(now.contains(r#""other" : { "command" : "keep", "args" : [] }"#));assert!(now.contains(r#""theme" : "dark""#));
        let mut value:Value=serde_json::from_str(&now).unwrap();
        value["mcpServers"]["outtake"]["env"]=serde_json::json!({"PRESERVE":"yes"});value["mcpServers"]["outtake"]["extra"]=true.into();
        fs::write(&path,serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        let root=f.dir.join("second");fs::create_dir(&root).unwrap();let next=Spec::new(&f.broker,&root).unwrap();
        let p=plan(review(client,&path,&next).unwrap());assert_eq!(p.change,Change::Update);assert_eq!(p.previous_root.as_deref(),Some(s.root_text()));
        p.apply().unwrap();
        let result:Value=serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(result["mcpServers"]["outtake"]["args"][1],next.root_text());
        assert_eq!(result["mcpServers"]["outtake"]["env"]["PRESERVE"],"yes");
        assert_eq!(result["mcpServers"]["outtake"]["extra"],true);
        assert_eq!(result["mcpServers"]["other"],value["mcpServers"]["other"]);
    }
}
#[test]
fn refuses_conflicts_and_invalid_duplicate_json(){
    let f=Fixture::new();let s=f.spec();let path=f.path(Client::Cursor);
    for data in [r#"{"mcpServers":{"outtake":{"command":"other","args":[]}}}"#,r#"{"mcpServers":{},"mcpServers":{}}"#,r#"{"mcpServers":{"outtake":{},"outtake":{}}}"#,r#"{"mcpServers":{},}"#]{
        fs::write(&path,data).unwrap();assert!(review(Client::Cursor,&path,&s).is_err());assert_eq!(fs::read_to_string(&path).unwrap(),data);
    }
    assert!(review(Client::Generic,&path,&s).is_err());
}
#[test]
fn stale_review_never_overwrites_external_edit(){
    let f=Fixture::new();let s=f.spec();let path=f.path(Client::Cursor);
    fs::write(&path,b"{}").unwrap();
    let p=plan(review(Client::Cursor,&path,&s).unwrap());
    fs::write(&path,b"{\"other\":true}").unwrap();
    assert!(p.apply().is_err());assert_eq!(fs::read(&path).unwrap(),b"{\"other\":true}");
    assert_eq!(fs::read_dir(&f.dir).unwrap().count(),3);
}
#[cfg(unix)]
#[test]
fn refuses_linked_config_file_or_parent(){
    use std::os::unix::fs::symlink;
    let f=Fixture::new();let s=f.spec();let path=f.path(Client::Cursor);
    let actual=f.dir.join("real.json");fs::write(&actual,b"{}").unwrap();symlink(&actual,&path).unwrap();
    assert!(review(Client::Cursor,&path,&s).is_err());
    let other=f.dir.join("link-dir");symlink(&f.root,&other).unwrap();
    assert!(review(Client::Cursor,&other.join("mcp.json"),&s).is_err());
    assert_eq!(fs::read(&actual).unwrap(),b"{}");
}
#[cfg(unix)]
#[test]
fn cancel_health_reaps_slow_child(){
    let f=Fixture::new();fs::write(&f.broker,b"#!/bin/sh\nsleep 20\n").unwrap();
    let cancel=std::sync::Arc::new(AtomicBool::new(false));let c=cancel.clone();
    let join=std::thread::spawn(move||{std::thread::sleep(Duration::from_millis(100));c.store(true,Ordering::Relaxed);});
    let start=Instant::now();assert!(health(&f.spec(),&cancel).is_err());join.join().unwrap();
    assert!(start.elapsed()<Duration::from_secs(2));
}
#[test]
fn real_packaged_broker_handshake(){
    let Some(binary)=std::env::var_os("OUTTAKE_TEST_MCP")else{return};
    let f=Fixture::new();let spec=Spec::new(Path::new(&binary),&f.root).unwrap();
    let h=health(&spec,&AtomicBool::new(false)).unwrap();
    assert_eq!(h.version,env!("CARGO_PKG_VERSION"));assert!(h.tools>=24);assert!(h.media_present);
}
