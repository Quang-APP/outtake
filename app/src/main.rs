#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use outtake::{brand, edit::Editor, settings::Settings, shell};

fn main() {
    outtake_ff::hush();
    outtake_ff::keep_log();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let is = |s: &str| args.first().is_some_and(|a| a == s);
    if is("--version") { println!("{} {}", brand::NAME, brand::VERSION); return; }
    let set = Settings::load();
    let size = set.window.unwrap_or([1440.0, 900.0]);
    let look = shell::Look { title: brand::NAME.into(), size: [size[0].max(1000.0), size[1].max(640.0)], min: [1000.0, 640.0], fixed: false, top: false, maximized: set.maximized };
    let files: Vec<std::path::PathBuf> = args.into_iter().map(Into::into).collect();
    let r = shell::run(look, move |st| { let mut e = Editor::new(st, set); if !files.is_empty() { use shell::Face; e.dropped(files, None); } Box::new(e) });
    if let Err(e) = r { eprintln!("{}: {e}", brand::NAME); std::process::exit(1); }
}
