//! Local MCP setup. This crate contains no UI, network service, or long-lived worker.
mod merge;
mod health;
mod atomic;
pub use merge::{Review,Plan,Change,Applied,review};
pub use health::{Health,HealthTest,health};
use serde_json::{Value,json};
use std::{ffi::OsStr,fs,path::{Path,PathBuf}};

pub const SERVER:&str="outtake";
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Client{Codex,ClaudeDesktop,Cursor,Copilot,Generic}
impl Client{
    pub const ALL:[Self;5]=[Self::Codex,Self::ClaudeDesktop,Self::Cursor,Self::Copilot,Self::Generic];
    pub fn name(self)->&'static str{match self{Self::Codex=>"Codex / ChatGPT local",Self::ClaudeDesktop=>"Claude Desktop",Self::Cursor=>"Cursor / Grok Build",Self::Copilot=>"GitHub Copilot",Self::Generic=>"Other MCP client"}}
    pub fn is_toml(self)->bool{self==Self::Codex}
    pub fn can_configure(self)->bool{self!=Self::Generic}
    pub fn setup_command(self)->Option<&'static str>{match self{Self::Codex=>Some("codex"),Self::Copilot=>Some("copilot"),_=>None}}
}
#[derive(Clone,Debug)]
pub struct Profile{
    pub client:Client,
    pub target:Option<PathBuf>,
    // A heuristic only; it never starts the client or reads its credentials.
    pub detected:bool,
    pub cli_found:bool,
}
fn var(name:&str)->Option<PathBuf>{std::env::var_os(name).filter(|s|!s.is_empty()).map(PathBuf::from).filter(|p|p.is_absolute())}
pub fn home()->Option<PathBuf>{if cfg!(windows){var("USERPROFILE")}else{var("HOME")}}
fn find_command(name:&str)->bool{
    let mut dirs=std::env::var_os("PATH").map(|v|std::env::split_paths(&v).filter(|p|p.is_absolute()).collect::<Vec<_>>()).unwrap_or_default();
    if let Some(h)=home(){dirs.extend([h.join(".local/bin"),h.join(".cargo/bin"),h.join(".npm-global/bin")]);}
    if cfg!(windows){if let Some(a)=var("APPDATA"){dirs.push(a.join("npm"));}if let Some(a)=var("LOCALAPPDATA"){dirs.push(a.join("Microsoft/WindowsApps"));}}
    let suffixes: &[&str]=if cfg!(windows){&[".exe",".cmd",".bat",""]}else{&[""]};
    dirs.iter().any(|d|suffixes.iter().any(|s|executable_file(&d.join(format!("{name}{s}")))))
}
fn executable_file(p:&Path)->bool{
    let Ok(m)=fs::metadata(p)else{return false};if !m.is_file(){return false}
    #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;m.permissions().mode()&0o111!=0}
    #[cfg(not(unix))]{true}
}
fn exists_dir(p:Option<&Path>)->bool{p.is_some_and(Path::is_dir)}
pub fn profile(client:Client)->Profile{
    let h=home();
    let global=|env:&str,relative:&str|var(env).or_else(||h.as_ref().map(|p|p.join(relative)));
    let config=if cfg!(windows){var("APPDATA")}else{var("XDG_CONFIG_HOME").or_else(||h.as_ref().map(|p|p.join(".config")))};
    let target=match client{
        Client::Codex=>global("CODEX_HOME",".codex").map(|p|p.join("config.toml")),
        Client::ClaudeDesktop=>config.map(|p|p.join("Claude").join("claude_desktop_config.json")),
        Client::Cursor=>h.as_ref().map(|p|p.join(".cursor").join("mcp.json")),
        Client::Copilot=>global("COPILOT_HOME",".copilot").map(|p|p.join("mcp-config.json")),
        Client::Generic=>None,
    };
    let cli_found=client.setup_command().is_some_and(find_command);
    let found_hint=match client{
        Client::Codex=>false,
        Client::Copilot=>false,
        Client::ClaudeDesktop=>find_command("claude-desktop")||find_command("Claude")||var("LOCALAPPDATA").is_some_and(|p|p.join("Programs/Claude/Claude.exe").is_file()),
        Client::Cursor=>find_command("cursor")||find_command("grok")||var("LOCALAPPDATA").is_some_and(|p|p.join("Programs/Cursor/Cursor.exe").is_file()),
        Client::Generic=>false,
    };
    let detected=cli_found||found_hint||exists_dir(target.as_ref().and_then(|p|p.parent()));
    Profile{client,target,detected,cli_found}
}
#[cfg(not(windows))]
fn managed_version_file(path:&Path,home:&Path)->bool{
    let Some(dir)=path.parent()else{return false};
    let Ok(root)=home.join(".local/lib/outtake-versions").canonicalize()else{return false};
    dir.parent()==Some(root.as_path())&&dir.join(".outtake-install").is_file()&&executable_file(&dir.join("outtake"))&&executable_file(&dir.join("outtake-mcp"))
}
#[cfg(not(windows))]
fn stable_command(broker:&Path,canonical:&Path,home:&Path)->Option<PathBuf>{
    let stable=home.join(".local/lib/outtake/outtake-mcp");
    (broker==stable&&managed_version_file(canonical,home)).then_some(stable)
}
pub fn locate_broker()->Option<PathBuf>{
    let current=std::env::current_exe().ok()?.canonicalize().ok()?;
    let filename=if cfg!(windows){"outtake-mcp.exe"}else{"outtake-mcp"};
    let sibling=current.with_file_name(filename);
    #[cfg(not(windows))]
    if let Some(h)=home(){
        let stable=h.join(".local/lib/outtake/outtake-mcp");
        if executable_file(&stable) && stable.canonicalize().ok().is_some_and(|p|p==sibling||managed_version_file(&p,&h)&&managed_version_file(&current,&h)){
            return Some(stable)
        }
    }
    if executable_file(&sibling){return Some(sibling);}
    // The normal current-user installer keeps the broker beside the desktop executable.
    // Never launch an arbitrary PATH executable using the same name.
    let fallback=if cfg!(windows){var("LOCALAPPDATA").map(|p|p.join("Programs/Outtake").join(filename))}else{home().map(|p|p.join(".local/lib/outtake").join(filename))};
    fallback.filter(|p|executable_file(p))
}
#[derive(Clone,Debug)]
pub struct Spec{broker:PathBuf,root:PathBuf,command:String,root_text:String}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Error{pub kind:&'static str,pub detail:String}
impl Error {
    pub fn new(kind:&'static str)->Self{Self{kind,detail:String::new()}}
    pub fn detail(kind:&'static str,detail:impl ToString)->Self{Self{kind,detail:detail.to_string()}}
}
impl std::fmt::Display for Error{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{if self.detail.is_empty(){write!(f,"{}",self.kind)}else{write!(f,"{}: {}",self.kind,self.detail)}}}
impl std::error::Error for Error{}
pub type Result<T>=std::result::Result<T,Error>;
fn config_text(p:&Path)->Result<String>{
    let s=p.to_str().ok_or_else(||Error::new("The path is not valid UTF-8."))?;
    #[cfg(windows)]let s=if let Some(t)=s.strip_prefix(r"\\?\UNC\"){format!(r"\\{t}")}else if let Some(t)=s.strip_prefix(r"\\?\"){t.to_owned()}else{s.to_owned()};
    #[cfg(not(windows))]let s=s.to_owned();
    if s.chars().any(char::is_control)||s.contains("${"){return Err(Error::new("The path contains unsupported control or variable characters."));}
    Ok(s)
}
impl Spec{
    pub fn new(broker:&Path,root:&Path)->Result<Self>{
        if !broker.is_absolute()||!executable_file(broker){return Err(Error::new("The Outtake MCP executable is missing."));}
        if broker.file_name()!=Some(OsStr::new(if cfg!(windows){"outtake-mcp.exe"}else{"outtake-mcp"})){return Err(Error::new("This is not the Outtake MCP executable."));}
        let canonical=broker.canonicalize().map_err(|e|Error::detail("The Outtake MCP executable is missing.",e))?;
        #[cfg(not(windows))]
        let command_path=home().and_then(|h|stable_command(broker,&canonical,&h)).unwrap_or_else(||canonical.clone());
        #[cfg(windows)]
        let command_path=canonical.clone();
        let broker=canonical;
        let root=root.canonicalize().map_err(|e|Error::detail("Choose an existing project folder.",e))?;
        if !root.is_dir()||root.parent().is_none(){return Err(Error::new("Choose an existing project folder, not the entire drive."));}
        let command=config_text(&command_path)?;let root_text=config_text(&root)?;
        Ok(Self{broker,root,command,root_text})
    }
    pub fn broker(&self)->&Path{&self.broker}
    pub fn root(&self)->&Path{&self.root}
    pub fn command(&self)->&str{&self.command}
    pub fn root_text(&self)->&str{&self.root_text}
    pub fn entry(&self,client:Client)->Value{
        let mut v=json!({"command":self.command,"args":["--root",self.root_text]});
        if client==Client::Copilot||client==Client::Cursor{v["type"]=json!("stdio");}
        if client==Client::Copilot{v["tools"]=json!(["*"]);}
        v
    }
    pub fn config(&self,client:Client)->String{
        if client.is_toml(){
            let cmd=toml_edit::Value::from(self.command.clone());
            let mut args=toml_edit::Array::new();args.push("--root");args.push(self.root_text.clone());
            format!("[mcp_servers.outtake]\ncommand = {cmd}\nargs = {args}\n")
        }else{serde_json::to_string_pretty(&json!({"mcpServers":{"outtake":self.entry(client)}})).expect("serializable config")+"\n"}
    }
    pub fn command_line(&self,client:Client)->String{
        let q=|s:&str|shell_quote(s,cfg!(windows));
        let mut parts=vec![];
        if let Some(c)=client.setup_command(){parts.extend([q(c),"mcp".into(),"add".into(),SERVER.into(),"--".into()]);}
        parts.extend([q(&self.command),"--root".into(),q(&self.root_text)]);
        format!("{}{}",if cfg!(windows){"& "}else{""},parts.join(" "))
    }
    pub(crate) fn recognizes(&self,old:&str)->bool{
        if old==self.command{return true;}
        let p=Path::new(old);if !p.is_absolute(){return false}
        let Ok(canonical)=p.canonicalize()else{return false};
        if canonical==self.broker{return true}
        #[cfg(not(windows))]
        if let Some(h)=home(){if canonical.file_name()==Some(OsStr::new("outtake-mcp"))&&managed_version_file(&canonical,&h)&&managed_version_file(&self.broker,&h){return true}}
        false
    }
}
pub fn shell_quote(s:&str,windows:bool)->String{
    if windows{format!("'{}'",s.replace('\'', "''"))}else{format!("'{}'",s.replace('\'', "'\\''"))}
}

#[cfg(all(test,unix))] mod installed_tests { use super::*; use std::os::unix::fs::{symlink,PermissionsExt};
    #[test] fn managed_installer_command_survives_payload_switch(){
        let root=std::env::temp_dir().join(format!("outtake-mcp-stable-{}",std::process::id()));let _=fs::remove_dir_all(&root);let lib=root.join(".local/lib");let versions=lib.join("outtake-versions");
        for name in ["release-one","release-two"]{let dir=versions.join(name);fs::create_dir_all(&dir).unwrap();fs::write(dir.join(".outtake-install"),b"").unwrap();for f in ["outtake","outtake-mcp"]{let p=dir.join(f);fs::write(&p,b"x").unwrap();fs::set_permissions(p,fs::Permissions::from_mode(0o700)).unwrap();}}
        let alias=lib.join("outtake");symlink(versions.join("release-one"),&alias).unwrap();let stable=alias.join("outtake-mcp");let a=stable.canonicalize().unwrap();assert_eq!(stable_command(&stable,&a,&root),Some(stable.clone()));
        fs::remove_file(&alias).unwrap();symlink(versions.join("release-two"),&alias).unwrap();let b=stable.canonicalize().unwrap();assert_ne!(a,b);assert_eq!(stable_command(&stable,&b,&root),Some(stable.clone()));
        assert_eq!(stable_command(&a,&a,&root),None);fs::remove_dir_all(root).unwrap();
    }
}
