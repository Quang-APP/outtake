//! Looks at files from outside and says what they are.
use outtake_core::{diary, Fps, Media, MediaKind, SEC, Take, Voice, from_us};
use std::path::{Path, PathBuf};

pub const FILMS: &[&str] = &["mp4", "mkv", "mov", "webm", "avi", "m4v", "gif", "ts", "mts", "wmv", "flv", "apng"];
pub const SOUNDS: &[&str] = &["mp3", "wav", "ogg", "flac", "m4a", "aac", "opus", "wma"];
pub const IMAGES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "svg", "tga", "tif", "tiff"];
pub fn ext(p: &Path) -> String { p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase()) }
pub fn known(p: &Path) -> bool { let e = ext(p); [FILMS, SOUNDS, IMAGES].iter().any(|l| l.contains(&e.as_str())) }

/// A file and, for recordings, the film of the camera that belongs to it.
pub struct Found { pub media: Media, pub camera: Option<Media> }

pub fn look(path: &Path) -> Result<Media, String> {
    let blank = |kind| Media { id: 0, path: path.to_string_lossy().into(), near: String::new(), kind, long: 0, w: 0, h: 0, turn: 0, fps: None, alpha: false, gop: 0, codec: String::new(), sounds: vec![], take: None };
    if ext(path) == "svg" {
        let d = std::fs::read(path).map_err(|e| e.to_string())?;
        let (w, h) = outtake_render::raster::vector_size(&d).ok_or("This drawing can't be read")?;
        return Ok(Media { w, h, alpha: true, codec: "svg".into(), ..blank(MediaKind::Vector) });
    }
    let p = outtake_ff::probe(path).map_err(|e| e.0)?;
    let sounds: Vec<Voice> = p.sound.iter().map(|s| Voice { stream: s.stream, name: s.name.clone() }).collect();
    // Cut off, and no room for a whole copy: then its length has to be found out.
    let us = if p.long <= 0 && !p.picture.as_ref().is_some_and(|i| i.still) { outtake_ff::measure(path) } else { p.long };
    let long = from_us(us);
    match p.picture {
        Some(i) if !i.still => {
            let notes = path.with_extension("notes");
            Ok(Media { long: from_us(if p.long <= 0 { us } else { i.long }.max(1)).max(SEC / 60), w: i.w as u32, h: i.h as u32, turn: i.turn, fps: Some(rate(i.fps)), alpha: i.alpha, gop: from_us(i.gop), codec: i.codec, sounds, take: notes.exists().then(|| notes.to_string_lossy().into()), ..blank(MediaKind::Film) })
        }
        Some(i) if sounds.is_empty() => Ok(Media { w: i.w as u32, h: i.h as u32, turn: i.turn, alpha: i.alpha, codec: i.codec, ..blank(MediaKind::Image) }),
        _ if !sounds.is_empty() => Ok(Media { long, codec: p.sound[0].codec.clone(), sounds, ..blank(MediaKind::Sound) }),
        _ => Err("There is neither picture nor sound in this file".into()),
    }
}
/// The rate as it was measured, unless it is a hair away from a usual one.
fn rate((n, d): (i32, i32)) -> Fps { if n <= 0 || d <= 0 { return Fps::new(30); } let f = Fps { n, d }; let near = Fps::near(f.f()); if (near.f() - f.f()).abs() < near.f() * 0.004 { near } else { f } }
fn camera(path: &Path) -> Option<PathBuf> { let s = path.file_stem()?.to_string_lossy(); if s.ends_with(".cam") { return None; } let c = path.with_file_name(format!("{s}.cam.mkv")); c.exists().then_some(c) }
/// A recording that was cut off has no end and no index. A whole copy is made beside it; the picture is not touched.
fn whole(path: &Path) -> Result<PathBuf, String> {
    if !matches!(ext(path).as_str(), "mkv" | "webm") { return Ok(path.into()); }
    let p = outtake_ff::probe(path).map_err(|e| e.0)?;
    let real = std::fs::metadata(path).map_or(0, |m| m.len());
    // Either it says nothing about its length, or it says more than there is.
    let broken = p.long <= 0 || real > 0 && outtake_ff::cut_off(path);
    if !broken { return Ok(path.into()); }
    let to = path.with_file_name(format!("{} (repaired).mkv", path.file_stem().unwrap_or_default().to_string_lossy()));
    if !to.exists() {
        let tmp = to.with_extension("part");
        // Where nothing can be written, or there is no room, the film itself still plays.
        if let Err(e) = outtake_ff::rewrite(path, &tmp, outtake_ff::Box_::Mkv).map_err(|e| e.0).and_then(|()| std::fs::rename(&tmp, &to).map_err(|e| e.to_string())) {
            diary::line(&format!("no whole copy of {}: {e}", path.display()));
            let _ = std::fs::remove_file(&tmp);
            return Ok(path.into());
        }
        let notes = path.with_extension("notes");
        if notes.exists() { let _ = std::fs::copy(notes, to.with_extension("notes")); }
    }
    Ok(to)
}
/// What FFmpeg says, in words that help.
fn plain(path: &Path, e: String) -> String {
    match std::fs::metadata(path) {
        Err(x) if x.kind() == std::io::ErrorKind::NotFound => return "This file isn't there any more".into(),
        Err(x) if x.kind() == std::io::ErrorKind::PermissionDenied => return "This file may not be read".into(),
        Ok(m) if m.len() == 0 => return "This file is empty".into(),
        Ok(_) if std::fs::File::open(path).is_err() => return "This file may not be read".into(),
        _ => {}
    }
    if e.contains("Invalid data") || e.contains("moov") || e.contains("End of file") { "This file is damaged, or it is no video, sound or picture".into() } else { e }
}
pub fn find(path: &Path) -> Result<Found, String> { seek(path).map_err(|e| { diary::line(&format!("can't read {}: {e}", path.display())); plain(path, e) }) }
fn seek(path: &Path) -> Result<Found, String> { let path = &whole(path)?; Ok(Found { media: look(path)?, camera: camera(path).and_then(|c| look(&c).ok()) }) }
pub fn take(m: &Media) -> Option<Take> { Some(Take::read(&std::fs::read_to_string(m.take.as_ref()?).ok()?)) }
/// Every file that can be used, folders looked through too.
pub fn gather(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = vec![];
    for p in paths {
        if p.is_dir() { let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| known(p)).collect(); v.sort(); out.extend(v); } else { out.push(p.clone()); }
    }
    out.retain(|p| !p.to_string_lossy().ends_with(".cam.mkv") || paths.contains(p));
    out
}
