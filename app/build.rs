//! Gives the Windows program its icon, version and manifest. Linux needs nothing here.
use std::{env, fs, path::PathBuf, process::Command};

fn msvc_rc() -> PathBuf {
    if let Some(path) = env::var_os("OUTTAKE_RC") {
        return path.into();
    }
    // Native GitHub Windows runners and local VS installations have a Windows
    // SDK resource compiler even when the Developer Command Prompt isn't active.
    let sdk = env::var_os("WindowsSdkDir").map(PathBuf::from).or_else(|| {
        env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Windows Kits/10"))
    }).expect("Windows SDK directory or OUTTAKE_RC is required");
    let mut versions: Vec<_> = fs::read_dir(sdk.join("bin"))
        .expect("Windows SDK bin directory is missing")
        .filter_map(Result::ok)
        .filter_map(|p| {
            let candidate = p.path().join("x64/rc.exe");
            candidate.is_file().then_some(candidate)
        }).collect();
    versions.sort();
    versions.pop().expect("Windows SDK x64 rc.exe is required to embed the Outtake icon")
}

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../packaging/windows");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={}", root.display());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo::rerun-if-env-changed=OUTTAKE_RC");
        let tool = msvc_rc();
        let rc = out_dir.join("outtake-version.rc");
        let res = out_dir.join("outtake.res");
        // Emit literal resource values rather than relying on differing
        // windres/rc.exe command-line quote rules.
        let resource_path = |name| format!("\"{}\"", root.join(name).to_string_lossy().replace('\\', "/"));
        let src = fs::read_to_string(root.join("outtake.rc")).expect("Read Windows resources")
            .replace("\"outtake.ico\"", &resource_path("outtake.ico"))
            .replace("\"outtake.manifest\"", &resource_path("outtake.manifest"))
            .replace("VER_COMMA", &format!("{},0", v.replace('.', ",")))
            .replace("VER_TEXT", &format!("\"{v}\""));
        fs::write(&rc, src).expect("Write native Windows resource script");
        let status = Command::new(&tool).current_dir(&root)
            .arg("/nologo").arg("/I").arg(&root)
            .arg("/fo").arg(&res).arg(&rc).status()
            .unwrap_or_else(|e| panic!("Could not start {}: {e}", tool.display()));
        assert!(status.success() && res.is_file(), "Native Windows resource compilation failed: {status}");
        // The supplied manifest contains our asInvoker, DPI and long-path
        // settings. Do not let the linker generate a competing manifest.
        println!("cargo::rustc-link-arg-bins=/MANIFEST:NO");
        println!("cargo::rustc-link-arg-bins={}", res.display());
        return;
    }
    let out = out_dir.join("res.o");
    let tool = if cfg!(windows) { "windres" } else { "x86_64-w64-mingw32-windres" };
    let done = Command::new(tool).current_dir(root).arg(format!("-DVER_COMMA={},0", v.replace('.', ","))).arg(format!("-DVER_TEXT=\\\"{v}\\\"")).args(["-O", "coff", "outtake.rc"]).arg(&out).status();
    match done { Ok(s) if s.success() => println!("cargo::rustc-link-arg-bins={}", out.display()), e => println!("cargo::warning=no icon in the program: {tool} did not run ({e:?})") }
}
