//! Stdio only; no daemon, network listener, device, model, or GPU initialization.
mod edits;
mod paths;
mod tools;
mod worker;

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use tools::Session;

const MAX_LINE: usize = 4 * 1024 * 1024;
const SUPPORTED: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

fn error(id: Value, code: i64, message: impl ToString) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message.to_string()}})
}
fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

fn dispatch(
    session: &mut Session,
    ready: &mut bool,
    version: &mut String,
    req: Value,
) -> Option<Value> {
    let Some(o) = req.as_object() else {
        return Some(error(Value::Null, -32600, "Expected a JSON-RPC object"));
    };
    let id = o.get("id").cloned();
    if o.get("jsonrpc") != Some(&json!("2.0"))
        || o.get("method").and_then(Value::as_str).is_none()
        || id
            .as_ref()
            .is_some_and(|v| !(v.is_string() || v.is_number() || v.is_null()))
    {
        return Some(error(Value::Null, -32600, "Invalid JSON-RPC request"));
    }
    let method = o["method"].as_str().unwrap();
    let params = o.get("params").cloned().unwrap_or_else(|| json!({}));
    // Notifications never receive a response. No work starts through notifications.
    let id = id?;
    if !params.is_object() {
        return Some(error(id, -32602, "params must be an object"));
    }
    if method == "initialize" {
        if *ready {
            return Some(error(id, -32600, "Already initialized"));
        }
        let Some(requested) = params["protocolVersion"].as_str() else {
            return Some(error(id, -32602, "protocolVersion required"));
        };
        *version = if SUPPORTED.contains(&requested) {
            requested
        } else {
            SUPPORTED[0]
        }
        .to_string();
        *ready = true;
        return Some(ok(
            id,
            json!({
                "protocolVersion":version,
                "capabilities":{"tools":{"listChanged":false}},
                "serverInfo":{"name":"outtake","version":env!("CARGO_PKG_VERSION")},
                "instructions":"Outtake edits a native .outtake project in memory; no device capture or network. Start with project_create/open, inspect project_summary and catalog, then apply an atomic batch with expected_revision. Use dry_run to plan, undo to recover, render_start and render_status for previews, and project_save to a new path. Times are seconds unless a native inspector or patch explicitly describes ticks (240000/s). Use stable IDs from results, do not guess. Review visual output before final export."
            }),
        ));
    }
    if method == "ping" {
        return Some(ok(id, json!({})));
    }
    if method == "server/discover" {
        return Some(error(id, -32601, "Legacy initialize handshake supported"));
    }
    if !*ready {
        return Some(error(id, -32002, "Initialize first"));
    }
    match method {
        "tools/list" => Some(ok(id, json!({"tools":tools::catalog_tools()}))),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return Some(error(id, -32602, "name required"));
            };
            if !tools::known_tool(name) {
                return Some(error(id, -32602, "Unknown tool"));
            }
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| session.call(name, args)))
                    .unwrap_or_else(|_| {
                        Err("Operation failed safely; no edit batch was committed".to_string())
                    });
            let (mut body, failed) = match result {
                Ok(v) => (v, false),
                Err(e) => (
                    json!({"error":e,"recovery":"Inspect current state, correct arguments, then retry. Failed edit batches leave the project unchanged."}),
                    true,
                ),
            };
            let image = body.as_object_mut().and_then(|o| o.remove("__image"));
            let mut r =
                json!({"content":[{"type":"text","text":body.to_string()}],"isError":failed});
            if let Some(image) = image {
                r["content"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"type":"image","data":image,"mimeType":"image/png"}));
            }
            if version == "2025-06-18" || version == "2025-11-25" {
                r["structuredContent"] = body;
            }
            Some(ok(id, r))
        }
        _ => Some(error(id, -32601, "Method not found")),
    }
}
fn main() -> io::Result<()> {
    let mut roots = vec![];
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--root" {
            roots
                .push(std::path::PathBuf::from(args.next().ok_or_else(|| {
                    io::Error::other("--root needs a directory")
                })?));
        } else if arg == "--version" {
            println!("outtake-mcp {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        } else if arg == "--help" {
            println!(
                "outtake-mcp --root <directory> [--root <directory>]  (MCP stdio, no listener)"
            );
            return Ok(());
        } else {
            return Err(io::Error::other("Unknown argument; see --help"));
        }
    }
    if roots.is_empty() {
        return Err(io::Error::other(
            "At least one explicit --root directory is required",
        ));
    }
    let mut session = Session::new(paths::Scope::new(roots).map_err(io::Error::other)?);
    let mut reader = io::stdin().lock();
    let mut writer = io::stdout().lock();
    let mut line = Vec::with_capacity(4096);
    let mut ready = false;
    let mut version = SUPPORTED[0].to_string();
    loop {
        line.clear();
        // Bound input before allocating a whole malicious line.
        let mut over = false;
        loop {
            let part = reader.fill_buf()?;
            if part.is_empty() {
                break;
            }
            let n = part
                .iter()
                .position(|b| *b == b'\n')
                .map_or(part.len(), |n| n + 1);
            if line.len() + n > MAX_LINE {
                over = true;
            }
            if !over {
                line.extend_from_slice(&part[..n]);
            }
            let done = part[n - 1] == b'\n';
            reader.consume(n);
            if done {
                break;
            }
        }
        if line.is_empty() && !over {
            break;
        }
        let response = if over {
            Some(error(Value::Null, -32700, "MCP message exceeds 4 MiB"))
        } else {
            match serde_json::from_slice::<Value>(&line) {
                Ok(v) => dispatch(&mut session, &mut ready, &mut version, v),
                Err(_) => Some(error(Value::Null, -32700, "Invalid JSON")),
            }
        };
        if let Some(r) = response {
            serde_json::to_writer(&mut writer, &r)?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
    Ok(())
}
