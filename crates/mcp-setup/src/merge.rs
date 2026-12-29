//! Review builds an exact surgical merge. It does not write anything.
use crate::{Client,Error,Result,SERVER,Spec,atomic};
use serde_json::Value;
use std::{collections::HashSet,ops::Range,path::{Path,PathBuf}};
use toml_edit::{Array,DocumentMut,Item,Table,Value as TomlValue};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Change {Create,Add,Update}
pub enum Review{Already{path:PathBuf},Ready(Plan)}
pub struct Plan{
    pub path:PathBuf,
    pub change:Change,
    pub previous_root:Option<String>,
    // Never expose the rest of a client config to UI/logs.
    pub(crate) before:Option<Vec<u8>>,
    pub(crate) after:Vec<u8>,
}
#[derive(Clone,Debug)]
pub struct Applied{pub path:PathBuf,pub backup:Option<PathBuf>,pub change:Change}
impl Plan{pub fn apply(self)->Result<Applied>{atomic::apply(self)}}
pub fn review(client:Client,path:&Path,spec:&Spec)->Result<Review>{
    if !client.can_configure(){return Err(Error::new("This client needs manual configuration."));}
    let before=atomic::read_config(path)?;
    let original=before.as_deref().unwrap_or(b"");
    let result=if client.is_toml(){merge_toml(original,spec)?}else{merge_json(original,spec,client)?};
    match result{
        None=>Ok(Review::Already{path:path.into()}),
        Some((after,mut change,previous_root))=>{
            if before.is_none(){change=Change::Create;}
            Ok(Review::Ready(Plan{path:path.into(),change,previous_root,before,after}))
        }
    }
}
fn invalid()->Error{Error::new("The client configuration is invalid or unsupported. Copy the entry and merge it manually.")}
fn conflict()->Error{Error::new("An unrelated or customized Outtake entry already exists. It was not overwritten.")}
fn decode_text(bytes:&[u8])->Result<&str>{std::str::from_utf8(bytes).map_err(|_|invalid())}

fn parse_toml(bytes:&[u8])->Result<DocumentMut>{decode_text(bytes)?.parse::<DocumentMut>().map_err(|_|invalid())}
fn args_toml(spec:&Spec)->Array{let mut a=Array::new();a.push("--root");a.push(spec.root_text());a}
fn server_table(spec:&Spec)->Table{let mut t=Table::new();t.insert("command",toml_edit::value(spec.command()));t.insert("args",toml_edit::value(args_toml(spec)));t}
fn old_scope(cmd:Option<&str>,args:Option<Vec<&str>>,spec:&Spec)->Result<Option<String>>{
    let cmd=cmd.ok_or_else(conflict)?;let args=args.ok_or_else(conflict)?;
    if !spec.recognizes(cmd)||args.len()!=2||args[0]!="--root"||!Path::new(args[1]).is_absolute(){return Err(conflict());}
    if cmd==spec.command()&&args[1]==spec.root_text(){Ok(None)}else{Ok(Some(args[1].to_owned()))}
}
fn merge_toml(before:&[u8],spec:&Spec)->Result<Option<(Vec<u8>,Change,Option<String>)>>{
    let mut doc=parse_toml(before)?;
    if !doc.contains_key("mcp_servers"){
        doc["mcp_servers"]=Item::Table(Table::new());
    }
    let servers=doc.get_mut("mcp_servers").and_then(Item::as_table_mut).ok_or_else(invalid)?;
    let (change,old)=if let Some(existing)=servers.get_mut(SERVER){
        let t=existing.as_table_like_mut().ok_or_else(conflict)?;
        if t.contains_key("url"){return Err(conflict());}
        let cmd=t.get("command").and_then(Item::as_str);
        let args=t.get("args").and_then(Item::as_array).and_then(|a|a.iter().map(TomlValue::as_str).collect::<Option<Vec<_>>>());
        let Some(old)=old_scope(cmd,args,spec)?else{return Ok(None)};
        // Only two owned transport fields change. Keep custom auth/tool/approval options and comments on unrelated entries.
        let cmd=toml_edit::value(spec.command());
        let args=toml_edit::value(args_toml(spec));
        t.insert("command",cmd);t.insert("args",args);
        (Change::Update,Some(old))
    }else{servers.insert(SERVER,Item::Table(server_table(spec)));(Change::Add,None)};
    let after=doc.to_string().into_bytes();
    parse_toml(&after)?;
    Ok(Some((after,change,old)))
}

// Scan exact byte spans of strict JSON objects. serde_json validates the entire syntax;
// this scanner additionally rejects duplicate keys in any object we edit, avoiding
// destructive replacement of ambiguous keys. Unrelated bytes are preserved verbatim.
fn ws(b:&[u8],i:&mut usize){while b.get(*i).is_some_and(|c|c.is_ascii_whitespace()){*i+=1;}}
fn string_end(b:&[u8],start:usize)->Result<usize>{
    if b.get(start)!=Some(&b'"'){return Err(invalid())}let mut i=start+1;
    while let Some(c)=b.get(i){match c{b'\\'=>{i+=2;},b'"'=>return Ok(i+1),_=>i+=1}}
    Err(invalid())
}
fn value_end(b:&[u8],start:usize)->Result<usize>{
    match b.get(start){
        Some(b'"')=>string_end(b,start),
        Some(b'{')|Some(b'[')=>{
            let mut depth=0usize;let mut i=start;
            while let Some(c)=b.get(i){match c{
                b'"'=>i=string_end(b,i)?,
                b'{'|b'['=>{depth+=1;i+=1;},
                b'}'|b']'=>{depth=depth.checked_sub(1).ok_or_else(invalid)?;i+=1;if depth==0{return Ok(i);}},
                _=>i+=1,
            }}Err(invalid())
        }
        Some(_)=>{let mut i=start;while b.get(i).is_some_and(|v|!matches!(v,b','|b'}'|b']')&&!v.is_ascii_whitespace()){i+=1;}if i==start{Err(invalid())}else{Ok(i)}},
        None=>Err(invalid())
    }
}
fn object_fields(b:&[u8],span:Range<usize>)->Result<Vec<(String,Range<usize>)>>{
    if b.get(span.start)!=Some(&b'{')||b.get(span.end.saturating_sub(1))!=Some(&b'}'){return Err(invalid())}
    let mut i=span.start+1;let mut fields=vec![];let mut seen=HashSet::new();
    loop{ws(b,&mut i);if b.get(i)==Some(&b'}'){return Ok(fields)}let end=string_end(b,i)?;
        let key:String=serde_json::from_slice(&b[i..end]).map_err(|_|invalid())?;
        if !seen.insert(key.clone()){return Err(invalid())}
        i=end;ws(b,&mut i);if b.get(i)!=Some(&b':'){return Err(invalid())}i+=1;ws(b,&mut i);let start=i;i=value_end(b,i)?;
        fields.push((key,start..i));ws(b,&mut i);match b.get(i){Some(b',')=>i+=1,Some(b'}')=>return Ok(fields),_=>return Err(invalid())}
    }
}
fn span_of(fields:&[(String,Range<usize>)],key:&str)->Option<Range<usize>>{fields.iter().find(|(name,_)|name==key).map(|(_,r)|r.clone())}
fn parse_json(before:&[u8])->Result<Value>{serde_json::from_slice(before).map_err(|_|invalid())}
fn insert_member(bytes:&[u8],span:Range<usize>,nonempty:bool,key:&str,value:&Value,indent:usize)->Result<Vec<u8>>{
    let mut at=span.end-1;
    while at>span.start+1&&bytes[at-1].is_ascii_whitespace(){at-=1;}
    let pad=" ".repeat(indent);
    let val=serde_json::to_string_pretty(value).map_err(|_|invalid())?.replace('\n',&format!("\n{pad}"));
    let key=serde_json::to_string(key).map_err(|_|invalid())?;
    let addition=format!("{}\n{pad}{key}: {val}",if nonempty{","}else{""});
    let mut after=Vec::with_capacity(bytes.len()+addition.len()+1);
    after.extend(&bytes[..at]);after.extend(addition.as_bytes());if at==span.end-1{after.extend(b"\n");}
    after.extend(&bytes[at..]);Ok(after)
}
fn replace_spans(bytes:&[u8],mut edits:Vec<(Range<usize>,String)>)->Vec<u8>{
    edits.sort_by_key(|(s,_)|s.start);
    let mut at=0;let mut out=vec![];
    for (r,text) in edits{out.extend(&bytes[at..r.start]);out.extend(text.as_bytes());at=r.end;}
    out.extend(&bytes[at..]);out
}
fn merge_json(before:&[u8],spec:&Spec,client:Client)->Result<Option<(Vec<u8>,Change,Option<String>)>>{
    // A blank/missing file is safe to create. Comments/trailing commas are deliberately
    // not rewritten: unsupported existing syntax is left byte-for-byte unchanged.
    let work=if before.iter().all(|b|b.is_ascii_whitespace()){b"{}\n".as_slice()}else{before};
    let original=parse_json(work)?;
    let map=original.as_object().ok_or_else(invalid)?;
    let mut start=0;ws(work,&mut start);let root_span=start..value_end(work,start)?;
    let root_fields=object_fields(work,root_span.clone())?;
    let mut expected=original.clone();
    let desired=spec.entry(client);
    let (after,change,old)=if let Some(servers)=map.get("mcpServers"){
        let servers=servers.as_object().ok_or_else(invalid)?;
        let table_span=span_of(&root_fields,"mcpServers").ok_or_else(invalid)?;
        let fields=object_fields(work,table_span.clone())?;
        if let Some(existing)=servers.get(SERVER){
            let object=existing.as_object().ok_or_else(conflict)?;
            if object.contains_key("url")||object.get("type").is_some_and(|v|!matches!(v.as_str(),Some("stdio"|"local"))){return Err(conflict());}
            let cmd=object.get("command").and_then(Value::as_str);
            let args=object.get("args").and_then(Value::as_array).and_then(|a|a.iter().map(Value::as_str).collect::<Option<Vec<_>>>());
            let Some(old)=old_scope(cmd,args,spec)?else{
                // Even an identical entry is not rewritten. Check its key syntax.
                object_fields(work,span_of(&fields,SERVER).ok_or_else(invalid)?)?;
                return Ok(None);
            };
            let old_fields=object_fields(work,span_of(&fields,SERVER).ok_or_else(invalid)?)?;
            let cmd=span_of(&old_fields,"command").ok_or_else(conflict)?;
            let args=span_of(&old_fields,"args").ok_or_else(conflict)?;
            expected["mcpServers"][SERVER]["command"]=desired["command"].clone();
            expected["mcpServers"][SERVER]["args"]=desired["args"].clone();
            let after=replace_spans(work,vec![(cmd,desired["command"].to_string()),(args,desired["args"].to_string())]);
            (after,Change::Update,Some(old))
        }else{
            expected["mcpServers"][SERVER]=desired.clone();
            (insert_member(work,table_span,!servers.is_empty(),SERVER,&desired,4)?,Change::Add,None)
        }
    }else{
        let entry=serde_json::json!({"outtake":desired});
        expected["mcpServers"]=entry.clone();
        (insert_member(work,root_span,!map.is_empty(),"mcpServers",&entry,2)?,Change::Add,None)
    };
    if parse_json(&after)?!=expected{return Err(invalid())}
    Ok(Some((after,change,old)))
}
