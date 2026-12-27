//! Where FFmpeg's libraries are: vendor/ffmpeg/<system>, made by tools/ffmpeg.sh, or the folder named by OUTTAKE_FFMPEG.
fn main() {
    println!("cargo:rerun-if-env-changed=OUTTAKE_FFMPEG");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    let here = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let at = std::env::var("OUTTAKE_FFMPEG").map(Into::into).unwrap_or_else(|_| here.join("../../vendor/ffmpeg").join(if os == "windows" { "windows" } else { "linux" }));
    let lib = at.join("lib");
    if !lib.exists() { println!("cargo:warning=FFmpeg is missing in {}. Run tools/ffmpeg.sh first.", lib.display()); }
    println!("cargo:rustc-link-search=native={}", lib.canonicalize().unwrap_or(lib).display());
    for l in ["avformat", "avcodec", "avfilter", "swscale", "swresample", "avutil"] { println!("cargo:rustc-link-lib=dylib={l}"); }
}
