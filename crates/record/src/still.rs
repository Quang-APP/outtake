//! One picture of the screen, as it is right now.
use std::path::Path;

/// Four bytes to a dot: red, green, blue, full.
#[derive(Clone, Default)]
pub struct Image { pub w: usize, pub h: usize, pub rgba: Vec<u8> }
impl Image {
    pub fn part(&self, x: usize, y: usize, w: usize, h: usize) -> Image {
        let (x, y) = (x.min(self.w), y.min(self.h));
        let (w, h) = (w.min(self.w - x), h.min(self.h - y));
        let mut rgba = Vec::with_capacity(w * h * 4);
        for r in y..y + h { rgba.extend_from_slice(&self.rgba[(r * self.w + x) * 4..(r * self.w + x + w) * 4]); }
        Image { w, h, rgba }
    }
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
        // Nothing on a screen can be seen through, and three bytes make smaller files.
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.set_compression(png::Compression::Fast);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        let rgb: Vec<u8> = self.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        w.write_image_data(&rgb).map_err(|e| e.to_string())?;
        w.finish().map_err(|e| e.to_string())?;
        Ok(out)
    }
    pub fn read(f: &Path) -> Result<Image, String> {
        let mut d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(f).map_err(|e| e.to_string())?));
        d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut r = d.read_info().map_err(|e| e.to_string())?;
        let mut b = vec![0; r.output_buffer_size().ok_or("too large")?];
        let i = r.next_frame(&mut b).map_err(|e| e.to_string())?;
        b.truncate(i.buffer_size());
        let rgba = match i.color_type { png::ColorType::Rgba => b, png::ColorType::GrayscaleAlpha => b.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(), _ => return Err("not a picture of a screen".into()) };
        Ok(Image { w: i.width as usize, h: i.height as usize, rgba: full(rgba) })
    }
}
fn full(mut v: Vec<u8>) -> Vec<u8> { for p in v.chunks_exact_mut(4) { p[3] = 255; } v }
#[allow(dead_code)]
fn turned(mut v: Vec<u8>) -> Vec<u8> { for p in v.chunks_exact_mut(4) { p.swap(0, 2); p[3] = 255; } v }

/// Takes it. "no" when the person didn't allow it. Beside it, where the screen with the pointer begins on the whole desk, if known.
pub fn take() -> Result<(Image, Option<(i32, i32)>), String> {
    if let Some(f) = std::env::var_os("OUTTAKE_STILL") { return Image::read(Path::new(&f)).map(|i| (i, None)); }
    here()
}
#[cfg(target_os = "linux")]
fn here() -> Result<(Image, Option<(i32, i32)>), String> {
    if !crate::asks() { return crate::linux::x11::still().map(|(i, x, y)| (i, Some((x, y)))); }
    let uri = crate::linux::portal::still().map_err(|e| e.to_string())?;
    let path = uri.strip_prefix("file://").ok_or("The desktop gave no picture")?;
    let mut b = vec![];
    let mut i = path.bytes();
    while let Some(c) = i.next() { if c == b'%' { let h: String = [i.next(), i.next()].into_iter().flatten().map(char::from).collect(); b.push(u8::from_str_radix(&h, 16).unwrap_or(b'?')); } else { b.push(c); } }
    let path = std::path::PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(b));
    let r = Image::read(&path);
    // It was written for this only.
    if r.is_ok() { let _ = std::fs::remove_file(&path); }
    r.map(|i| (i, None))
}
#[cfg(windows)]
fn here() -> Result<(Image, Option<(i32, i32)>), String> { crate::win::still().map(|(w, h, v, x, y)| (Image { w, h, rgba: turned(v) }, Some((x, y)))) }
#[cfg(not(any(windows, target_os = "linux")))]
fn here() -> Result<(Image, Option<(i32, i32)>), String> { Err("not on this system".into()) }

/// Puts a picture where everything can paste it from. On Linux this holds it until something else is copied, so it wants a program of its own.
#[cfg(target_os = "linux")]
pub fn hold(png: Vec<u8>, ready: impl FnOnce()) -> Result<(), String> { crate::linux::x11::hold(png, ready) }
#[cfg(windows)]
pub fn copy(i: &Image) -> Result<(), String> { crate::win::copy(i) }
#[cfg(target_os = "linux")]
pub(crate) fn from_blue(w: usize, h: usize, v: Vec<u8>) -> Image { Image { w, h, rgba: turned(v) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_part_is_cut_and_comes_back() {
        let i = Image { w: 7, h: 5, rgba: (0..35u8).flat_map(|n| [n, n * 2, 200, 255]).collect() };
        let p = i.part(2, 1, 9, 3);
        assert_eq!((p.w, p.h, p.rgba[0]), (5, 3, 9));
        let f = std::env::temp_dir().join(format!("outtake-still-{}.png", std::process::id()));
        std::fs::write(&f, p.png().unwrap()).unwrap();
        let q = Image::read(&f).unwrap();
        assert!(q.w == 5 && q.h == 3 && q.rgba == p.rgba);
        let _ = std::fs::remove_file(f);
    }
}
