//! Pictures from memory: turned into what encoders take, with the pointer painted on.
use crate::*;
use outtake_ff::sys;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Four bytes for each dot.
#[derive(Clone, Copy)]
pub struct Pixels<'a> { pub data: &'a [u8], pub stride: usize, pub w: usize, pub h: usize, /// Red comes first, not blue.
    pub red: bool }
/// The pointer: its picture (red, green, blue, see-through, already multiplied) and where its top left corner is.
#[derive(Clone, Default)]
pub struct Arrow { pub rgba: Vec<u8>, pub w: usize, pub h: usize, pub x: i32, pub y: i32, pub hot: (i32, i32), pub on: bool }

/// Makes NV12 pictures of a fixed size from whatever comes.
pub struct Mill { pub w: usize, pub h: usize, crop: Option<[u32; 4]>, small: Vec<u8> }
impl Mill {
    pub fn new(w: usize, h: usize, crop: Option<[u32; 4]>) -> Mill { Mill { w, h, crop, small: vec![] } }
    /// The part of a picture that is wanted, kept inside of it.
    pub fn part(crop: Option<[u32; 4]>, w: usize, h: usize) -> [usize; 4] {
        match crop { None => [0, 0, w, h], Some([x, y, cw, ch]) => { let x = (x as usize).min(w.saturating_sub(16)); let y = (y as usize).min(h.saturating_sub(16)); [x, y, (cw as usize).clamp(16, (w - x).max(16)), (ch as usize).clamp(16, (h - y).max(16))] } }
    }
    pub fn turn(&mut self, p: Pixels, arrow: Option<&Arrow>) -> Result<Raw, String> {
        let [x, y, cw, ch] = Self::part(self.crop, p.w, p.h);
        let data = &p.data[(y * p.stride + x * 4).min(p.data.len())..];
        if data.len() < (ch - 1) * p.stride + cw * 4 { return Err("a picture was cut short".into()); }
        let mut raw = Raw::picture(sys::AV_PIX_FMT_NV12 as i32, self.w, self.h).map_err(|e| e.0)?;
        // How it lies in the film: whole, in the middle.
        let k = (self.w as f64 / cw as f64).min(self.h as f64 / ch as f64);
        let (fw, fh) = (((cw as f64 * k) as usize + 1) & !1, ((ch as f64 * k) as usize + 1) & !1);
        let same = cw.abs_diff(self.w) < 2 && ch.abs_diff(self.h) < 2;
        if same { nv12(data, p.stride, p.red, &mut raw, cw.min(self.w) & !1, ch.min(self.h) & !1, 0, 0, self.h); }
        else {
            let (fw, fh) = (fw.min(self.w), fh.min(self.h));
            let mut small = std::mem::take(&mut self.small);
            small.resize(fw * fh * 4, 0);
            shrink(data, p.stride, cw, ch, &mut small, fw, fh);
            let (ox, oy) = (((self.w - fw) / 2) & !1, ((self.h - fh) / 2) & !1);
            if (fw, fh) != (self.w, self.h) { black(&mut raw, self.h); }
            nv12(&small, fw * 4, p.red, &mut raw, fw, fh, ox, oy, self.h);
            self.small = small;
        }
        if let Some(a) = arrow && a.on { self.arrow(&mut raw, a, p.w, p.h); }
        Ok(raw)
    }
    /// Paints the pointer of a desktop of this size onto a finished picture.
    pub fn arrow(&self, raw: &mut Raw, a: &Arrow, w: usize, h: usize) {
        let [x, y, cw, ch] = Self::part(self.crop, w, h);
        let k = (self.w as f64 / cw as f64).min(self.h as f64 / ch as f64);
        let same = cw.abs_diff(self.w) < 2 && ch.abs_diff(self.h) < 2;
        let (k, ox, oy) = if same { (1.0, 0.0, 0.0) } else { (k, (self.w as f64 - cw as f64 * k) / 2.0, (self.h as f64 - ch as f64 * k) / 2.0) };
        stamp(raw, self.w, self.h, a, (a.x as f64 - x as f64) * k + ox, (a.y as f64 - y as f64) * k + oy, k);
    }
}
fn black(r: &mut Raw, h: usize) { r.plane_mut(0, h).fill(16); r.plane_mut(1, h / 2).fill(128); }
/// Averages all dots that fall together, so that small letters stay readable.
fn shrink(src: &[u8], stride: usize, w: usize, h: usize, out: &mut [u8], ow: usize, oh: usize) {
    let part = |i: usize, n: usize, of: usize| { let a = i * of / n; let b = ((i + 1) * of).div_ceil(n).max(a + 1).min(of); (a, b) };
    let cols: Vec<(usize, usize)> = (0..ow).map(|i| part(i, ow, w)).collect();
    std::thread::scope(|s| for (n, rows) in out.chunks_mut(ow * 4 * oh.div_ceil(3)).enumerate() {
        let cols = &cols;
        s.spawn(move || for (j, row) in rows.chunks_exact_mut(ow * 4).enumerate() {
            let (y0, y1) = part(n * oh.div_ceil(3) + j, oh, h);
            for (o, &(x0, x1)) in row.chunks_exact_mut(4).zip(cols) {
                let mut sum = [0u32; 3];
                for y in y0..y1 { for p in src[y * stride + x0 * 4..y * stride + x1 * 4].chunks_exact(4) { for k in 0..3 { sum[k] += p[k] as u32; } } }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                for k in 0..3 { o[k] = ((sum[k] + n / 2) / n) as u8; }
            }
        });
    });
}
/// Video colours after BT.709, 16 to 235.
#[allow(clippy::too_many_arguments)]
fn nv12(src: &[u8], stride: usize, red: bool, out: &mut Raw, w: usize, h: usize, ox: usize, oy: usize, rows: usize) {
    let (ys, cs) = (out.stride(0), out.stride(1));
    let luma: &mut [u8] = unsafe { let p = out.plane_mut(0, rows); std::slice::from_raw_parts_mut(p.as_mut_ptr(), p.len()) };
    let chroma = out.plane_mut(1, rows / 2);
    let bands = if w * h > 1_500_000 { 3 } else { 1 };
    let step = (h / 2).div_ceil(bands) * 2;
    std::thread::scope(|s| {
        for (n, (y, c)) in luma[oy * ys..].chunks_mut(step * ys).zip(chroma[oy / 2 * cs..].chunks_mut(step / 2 * cs)).enumerate().take(bands) {
            let first = n * step;
            let count = step.min(h.saturating_sub(first));
            let mut go = move || for j in (0..count).step_by(2) {
                let a = &src[(first + j) * stride..][..w * 4];
                let b = &src[(first + j + 1) * stride..][..w * 4];
                let (y0, y1) = y[j * ys..].split_at_mut(ys);
                if red { line::<0, 2>(a, &mut y0[ox..ox + w]); line::<0, 2>(b, &mut y1[ox..ox + w]); hues::<0, 2>(a, b, &mut c[j / 2 * cs + ox..][..w]); }
                else { line::<2, 0>(a, &mut y0[ox..ox + w]); line::<2, 0>(b, &mut y1[ox..ox + w]); hues::<2, 0>(a, b, &mut c[j / 2 * cs + ox..][..w]); }
            };
            if bands == 1 { go(); } else { s.spawn(go); }
        }
    });
}
fn line<const R: usize, const B: usize>(p: &[u8], y: &mut [u8]) { for (o, p) in y.iter_mut().zip(p.chunks_exact(4)) { *o = ((p[R] as u16 * 47 + p[1] as u16 * 157 + p[B] as u16 * 16 + 128) >> 8) as u8 + 16; } }
fn hues<const R: usize, const B: usize>(a: &[u8], b: &[u8], c: &mut [u8]) {
    for ((o, a), b) in c.chunks_exact_mut(2).zip(a.chunks_exact(8)).zip(b.chunks_exact(8)) {
        let s = |k: usize| a[k] as i32 + a[k + 4] as i32 + b[k] as i32 + b[k + 4] as i32;
        let (r, g, l) = (s(R), s(1), s(B));
        o[0] = ((-26 * r - 86 * g + 112 * l + 512) >> 10).wrapping_add(128) as u8;
        o[1] = ((112 * r - 102 * g - 10 * l + 512) >> 10).wrapping_add(128) as u8;
    }
}
/// Paints the pointer onto a finished picture.
fn stamp(r: &mut Raw, w: usize, h: usize, a: &Arrow, x: f64, y: f64, k: f64) {
    if a.w == 0 || a.rgba.len() < a.w * a.h * 4 { return; }
    let (aw, ah) = ((a.w as f64 * k).ceil() as i32, (a.h as f64 * k).ceil() as i32);
    let (x0, y0) = (x.round() as i32, y.round() as i32);
    let (ys, cs) = (r.stride(0), r.stride(1));
    let dot = |i: i32, j: i32| { let (u, v) = (((i as f64 + 0.5) / k) as usize, ((j as f64 + 0.5) / k) as usize); let n = (v.min(a.h - 1) * a.w + u.min(a.w - 1)) * 4; let p = &a.rgba[n..n + 4]; [p[0] as i32, p[1] as i32, p[2] as i32, p[3] as i32] };
    let luma = r.plane_mut(0, h);
    for j in 0..ah { for i in 0..aw { let (px, py) = (x0 + i, y0 + j); if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 { continue; } let [cr, g, b, al] = dot(i, j); if al == 0 { continue; } let o = &mut luma[py as usize * ys + px as usize]; *o = ((*o as i32 - 16) * (255 - al) / 255 + 16 + ((cr * 47 + g * 157 + b * 16) >> 8)).clamp(16, 235) as u8; } }
    let chroma = r.plane_mut(1, h / 2);
    for j in 0..=ah / 2 { for i in 0..=aw / 2 {
        let (px, py) = ((x0 >> 1) + i, (y0 >> 1) + j);
        if px < 0 || py < 0 || px >= w as i32 / 2 || py >= h as i32 / 2 { continue; }
        let (mut sum, mut n) = ([0i32; 4], 0);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] { let (u, v) = (px * 2 + dx - x0, py * 2 + dy - y0); n += 1; if u < 0 || v < 0 || u >= aw || v >= ah { continue; } let d = dot(u, v); for q in 0..4 { sum[q] += d[q]; } }
        let [cr, g, b, al] = sum.map(|s| s / n);
        if al == 0 { continue; }
        let o = &mut chroma[py as usize * cs + px as usize * 2..][..2];
        o[0] = ((o[0] as i32 - 128) * (255 - al) / 255 + 128 + ((-26 * cr - 86 * g + 112 * b) >> 8)).clamp(16, 240) as u8;
        o[1] = ((o[1] as i32 - 128) * (255 - al) / 255 + 128 + ((112 * cr - 102 * g - 10 * b) >> 8)).clamp(16, 240) as u8;
    } }
}

/// A test picture: bars, a moving block and a flash every second.
pub fn stripes(w: u32, h: u32, p: Plan, sink: Arc<dyn Sink>) -> Result<Running, String> {
    struct End(Arc<AtomicBool>);
    impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); } }
    let stop = Arc::new(AtomicBool::new(false));
    let end = End(stop.clone());
    let [_, _, cw, ch] = Mill::part(p.crop, w as usize, h as usize);
    let (ow, oh) = fit(cw as u32, ch as u32, p.high);
    sink.ready(Ready { w: ow, h: oh, pool: None, way: "test".into() });
    std::thread::spawn(move || {
        let (w, h) = (w as usize, h as usize);
        let mut b = vec![0u8; w * h * 4];
        for y in 0..h { for x in 0..w { let c = [[190u8, 90, 40], [60, 170, 230], [90, 200, 120], [200, 190, 70], [230, 110, 200]][x * 5 / w]; b[(y * w + x) * 4..][..3].copy_from_slice(&c); } }
        let clean = b.clone();
        let mut mill = Mill::new(ow, oh, p.crop);
        let begun = Instant::now();
        let mut n = 0u64;
        while !stop.load(Relaxed) {
            let t = begun.elapsed().as_secs_f64();
            b.copy_from_slice(&clean);
            // By the clock on the wall, so that another program can beep at the same time.
            let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            let x = ((t * 0.25).fract() * (w - 100) as f64) as usize;
            for y in h / 3..h / 3 + 100.min(h / 3) { b[(y * w + x) * 4..][..400].fill(if wall.fract() < 0.1 { 255 } else { 20 }); }
            if let Ok(raw) = mill.turn(Pixels { data: &b, stride: w * 4, w, h, red: false }, None) { sink.shot(Shot { raw: Arc::new(raw), at: Instant::now(), pointer: Some((x as f32 / w as f32, 0.4)) }); }
            n += 1;
            std::thread::sleep((begun + std::time::Duration::from_secs_f64(n as f64 / p.fps as f64)).saturating_duration_since(Instant::now()));
        }
    });
    Ok(Running(Box::new(end)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn one(bgr: [u8; 3], w: usize, h: usize, ow: usize, oh: usize) -> (u8, u8, u8) {
        let b: Vec<u8> = (0..w * h).flat_map(|_| [bgr[0], bgr[1], bgr[2], 255]).collect();
        let mut r = Mill::new(ow, oh, None).turn(Pixels { data: &b, stride: w * 4, w, h, red: false }, None).unwrap();
        let (s0, s1) = (r.stride(0), r.stride(1));
        let y = r.plane_mut(0, oh)[oh / 2 * s0 + ow / 2];
        let c = &r.plane_mut(1, oh / 2)[oh / 4 * s1 + ow / 4 * 2..][..2];
        (y, c[0], c[1])
    }
    #[test]
    fn colours_are_right() {
        let near = |a: (u8, u8, u8), b: (u8, u8, u8)| assert!([(a.0, b.0), (a.1, b.1), (a.2, b.2)].iter().all(|(x, y)| x.abs_diff(*y) <= 2), "{a:?} {b:?}");
        near(one([255, 255, 255], 64, 64, 64, 64), (235, 128, 128));
        near(one([0, 0, 0], 64, 64, 64, 64), (16, 128, 128));
        near(one([0, 0, 255], 64, 64, 64, 64), (63, 102, 240));
        near(one([255, 0, 0], 2000, 1200, 2000, 1200), (32, 240, 118));
        near(one([0, 255, 0], 200, 120, 100, 60), (173, 42, 26));
        // A tall window in a wide film stands in the middle.
        near(one([0, 255, 0], 60, 120, 200, 120), (173, 42, 26));
    }
    #[test]
    fn the_pointer_is_painted() {
        let b = vec![0u8; 64 * 64 * 4];
        let a = Arrow { rgba: vec![255; 8 * 8 * 4], w: 8, h: 8, x: 60, y: 28, hot: (0, 0), on: true };
        let mut r = Mill::new(64, 64, None).turn(Pixels { data: &b, stride: 256, w: 64, h: 64, red: false }, Some(&a)).unwrap();
        let s = r.stride(0);
        assert!(r.plane_mut(0, 64)[30 * s + 62] > 230);
        assert_eq!(r.plane_mut(0, 64)[30 * s + 50], 16);
    }
    #[test]
    fn sizes_are_even_and_never_larger() {
        assert_eq!(fit(2560, 1440, Some(1080)), (1920, 1080));
        assert_eq!(fit(1366, 767, None), (1366, 768));
        assert_eq!(fit(1080, 1920, Some(1440)), (1080, 1920));
    }
}
