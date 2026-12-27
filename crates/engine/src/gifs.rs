//! Writes GIFs that look better than 256 colours should: the colours are chosen from the whole film, steps between
//! them are scattered, and only what changes from picture to picture is written.
use std::{borrow::Cow, io::Write};

/// Counts the colours of a few pictures and picks the best 255.
pub struct Colors { hist: Vec<u32> }
const BITS: usize = 5;
fn cell(r: u8, g: u8, b: u8) -> usize { (r as usize >> 3) << 10 | (g as usize >> 3) << 5 | b as usize >> 3 }
impl Default for Colors { fn default() -> Self { Colors { hist: vec![0; 1 << (3 * BITS)] } } }
impl Colors {
    pub fn look(&mut self, rgba: &[u8]) { for p in rgba.chunks_exact(4).step_by(3) { self.hist[cell(p[0], p[1], p[2])] += 1; } }
    pub fn pick(&self) -> Palette {
        struct Lump { cells: Vec<(usize, u32)> }
        let at = |c: usize, k: usize| (c >> (10 - 5 * k)) & 31;
        let spread = |l: &Lump| -> (usize, f32) {
            let n: f32 = l.cells.iter().map(|c| (c.1 as f32).sqrt()).sum();
            (0..3).map(|k| { let m = l.cells.iter().map(|c| at(c.0, k) as f32 * (c.1 as f32).sqrt()).sum::<f32>() / n; let v = l.cells.iter().map(|c| (at(c.0, k) as f32 - m).powi(2) * (c.1 as f32).sqrt()).sum::<f32>(); (k, v * [0.8, 1.3, 0.5][k]) }).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap()
        };
        let mut lumps = vec![Lump { cells: self.hist.iter().copied().enumerate().filter(|c| c.1 > 0).collect() }];
        if lumps[0].cells.is_empty() { lumps[0].cells.push((0, 1)); }
        while lumps.len() < 255 {
            let Some((i, k)) = lumps.iter().enumerate().filter(|l| l.1.cells.len() > 1).map(|(i, l)| { let (k, v) = spread(l); (i, k, v) }).max_by(|a, b| a.2.total_cmp(&b.2)).map(|x| (x.0, x.1)) else { break };
            let mut l = lumps.swap_remove(i);
            l.cells.sort_by_key(|c| at(c.0, k));
            let all: f32 = l.cells.iter().map(|c| (c.1 as f32).sqrt()).sum();
            let (mut s, mut cut) = (0.0, 1);
            for (n, c) in l.cells.iter().enumerate() { s += (c.1 as f32).sqrt(); if s >= all * 0.5 { cut = (n + 1).min(l.cells.len() - 1); break; } }
            let r = l.cells.split_off(cut.max(1));
            lumps.push(l);
            lumps.push(Lump { cells: r });
        }
        let colors: Vec<[u8; 3]> = lumps.iter().map(|l| { let n: f32 = l.cells.iter().map(|c| c.1 as f32).sum(); std::array::from_fn(|k| (l.cells.iter().map(|c| at(c.0, k) as f32 * c.1 as f32).sum::<f32>() / n * 255.0 / 31.0).round() as u8) }).collect();
        let near = |r: i32, g: i32, b: i32| colors.iter().enumerate().min_by_key(|(_, c)| { let (x, y, z) = (c[0] as i32 - r, c[1] as i32 - g, c[2] as i32 - b); x * x * 3 + y * y * 5 + z * z * 2 }).unwrap().0 as u8;
        let map = (0..1usize << 15).map(|c| near(at(c, 0) as i32 * 255 / 31, at(c, 1) as i32 * 255 / 31, at(c, 2) as i32 * 255 / 31)).collect();
        // How far two neighbours in the palette are apart decides how much is scattered.
        let step = 255.0 / (colors.len() as f32).cbrt() * 0.42;
        Palette { colors, map, step }
    }
}
pub struct Palette { colors: Vec<[u8; 3]>, map: Vec<u8>, step: f32 }
const BAYER: [[u8; 8]; 8] = [[0, 32, 8, 40, 2, 34, 10, 42], [48, 16, 56, 24, 50, 18, 58, 26], [12, 44, 4, 36, 14, 46, 6, 38], [60, 28, 52, 20, 62, 30, 54, 22], [3, 35, 11, 43, 1, 33, 9, 41], [51, 19, 59, 27, 49, 17, 57, 25], [15, 47, 7, 39, 13, 45, 5, 37], [63, 31, 55, 23, 61, 29, 53, 21]];
pub struct Gif<W: Write> { e: gif::Encoder<W>, pal: Palette, w: usize, h: usize, last: Vec<u8>, wait: Option<gif::Frame<'static>> }
impl<W: Write> Gif<W> {
    pub fn new(w: W, width: usize, height: usize, pal: Palette) -> Result<Self, String> {
        let flat: Vec<u8> = pal.colors.iter().flatten().copied().chain([0; 3]).collect();
        let mut e = gif::Encoder::new(w, width as u16, height as u16, &flat).map_err(|e| e.to_string())?;
        e.set_repeat(gif::Repeat::Infinite).map_err(|e| e.to_string())?;
        Ok(Gif { e, pal, w: width, h: height, last: vec![], wait: None })
    }
    /// `long` in hundredths of a second.
    pub fn add(&mut self, rgba: &[u8], long: u16) -> Result<(), String> {
        let none = self.pal.colors.len() as u8;
        let mut now = vec![0u8; self.w * self.h];
        for y in 0..self.h { for x in 0..self.w {
            let p = &rgba[(y * self.w + x) * 4..][..3];
            let d = (BAYER[y & 7][x & 7] as f32 / 63.0 - 0.5) * self.pal.step;
            let q = |v: u8| (v as f32 + d).clamp(0.0, 255.0) as u8;
            now[y * self.w + x] = self.pal.map[cell(q(p[0]), q(p[1]), q(p[2]))];
        } }
        let (mut x0, mut y0, mut x1, mut y1) = (0, 0, self.w, self.h);
        let mut out = now.clone();
        if !self.last.is_empty() {
            (x0, y0, x1, y1) = (self.w, self.h, 0, 0);
            for y in 0..self.h { for x in 0..self.w { let i = y * self.w + x; if now[i] == self.last[i] { out[i] = none; } else { x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1); } } }
            if x1 <= x0 { if let Some(f) = &mut self.wait { f.delay += long; } return Ok(()); }
        }
        let first = self.last.is_empty();
        self.last = now;
        let buf: Vec<u8> = (y0..y1).flat_map(|y| out[y * self.w + x0..y * self.w + x1].iter().copied()).collect();
        self.flush()?;
        self.wait = Some(gif::Frame { delay: long, dispose: gif::DisposalMethod::Keep, transparent: (!first).then_some(none), left: x0 as u16, top: y0 as u16, width: (x1 - x0) as u16, height: (y1 - y0) as u16, palette: None, buffer: Cow::Owned(buf), ..Default::default() });
        Ok(())
    }
    fn flush(&mut self) -> Result<(), String> { if let Some(f) = self.wait.take() { self.e.write_frame(&f).map_err(|e| e.to_string())?; } Ok(()) }
    pub fn end(mut self) -> Result<(), String> { self.flush() }
}
