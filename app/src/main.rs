#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use outtake::{brand, door, edit::Editor, settings::Settings, shell};
use outtake_core::diary;

fn begin(who: &str) { diary::open(&outtake_engine::store::data(), who, brand::VERSION); }

fn main() {
    outtake_ff::hush();
    outtake_ff::keep_log();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let is = |s: &str| args.first().is_some_and(|a| a == s);
    if is("--version") { println!("{} {}", brand::NAME, brand::VERSION); return; }
    let word = |n: usize| args.get(n).map(|a| a.to_string_lossy().to_string()).unwrap_or_default();
    if is("--still") { begin("still"); outtake::still::run(std::time::Duration::from_millis(word(1).parse().unwrap_or(0))); diary::close(); return; }
    #[cfg(target_os = "linux")]
    if is("--hold") { outtake::still::hold(std::path::Path::new(&word(1))); return; }
    // What a shortcut calls. Starting to record opens the recorder if need be.
    if is("signal") {
        let what = word(1);
        if what == "still" { begin("still"); outtake::still::run(Default::default()); diary::close(); return; }
        if !door::knock("recorder", &what) && what == "toggle" { begin("recorder"); outtake::rec::run(true); diary::close(); }
        return;
    }
    if is("shortcuts") { outtake::hot::set(word(1) == "on"); return; }
    if is("--record") { if !door::knock("recorder", "show") { begin("recorder"); outtake::rec::run(false); diary::close(); } return; }
    // A recording goes to the editor that is open already.
    if is("--take") { if door::knock("editor", &format!("take {}", word(1))) { return; } }
    let args: Vec<_> = if is("--take") { args[1..].to_vec() } else { args };
    begin("editor");
    let set = Settings::load();
    let size = set.window.unwrap_or([1440.0, 900.0]);
    let look = shell::Look { title: brand::NAME.into(), size: [size[0].max(1000.0), size[1].max(640.0)], min: [1000.0, 640.0], fixed: false, top: false, maximized: set.maximized, cover: None };
    let files: Vec<std::path::PathBuf> = args.into_iter().map(Into::into).collect();
    let r = shell::run(look, move |st| { let mut e = Editor::new(st, set); if !files.is_empty() { use shell::Face; e.dropped(files, None); } Box::new(e) });
    diary::close();
    if let Err(e) = r { eprintln!("{}: {e}", brand::NAME); std::process::exit(1); }
}
