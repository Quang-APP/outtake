use crate::*;
use std::sync::Arc;

/// One picture or a piece of sound. Cheap to pass on: copies share the same memory.
pub struct Raw(pub(crate) *mut sys::AVFrame);
unsafe impl Send for Raw {}
unsafe impl Sync for Raw {}
impl Raw {
    pub fn new() -> Raw { unsafe { let p = sys::av_frame_alloc(); assert!(!p.is_null()); Raw(p) } }
    pub fn ptr(&self) -> *mut sys::AVFrame { self.0 }
    pub(crate) fn get(&self) -> &sys::AVFrame { unsafe { &*self.0 } }
    /// Memory for a picture of this shape, ready to be written.
    pub fn picture(format: i32, w: usize, h: usize) -> Result<Raw> {
        let f = Raw::new();
        unsafe { (*f.0).format = format; (*f.0).width = w as i32; (*f.0).height = h as i32; ok(sys::av_frame_get_buffer(f.0, 64))?; }
        Ok(f)
    }
    pub fn stride(&self, n: usize) -> usize { self.get().linesize[n].unsigned_abs() as usize }
    #[allow(clippy::mut_from_ref)]
    pub fn plane_mut(&mut self, n: usize, rows: usize) -> &mut [u8] { unsafe { std::slice::from_raw_parts_mut(self.get().data[n], self.stride(n) * rows) } }
    pub fn pts(&self) -> i64 { self.get().pts }
    pub fn set_pts(&mut self, t: i64) { unsafe { (*self.0).pts = t } }
    pub fn again(&self) -> Raw { let f = Raw::new(); unsafe { sys::av_frame_ref(f.0, self.0); } f }
}
impl Default for Raw { fn default() -> Self { Raw::new() } }
impl Drop for Raw { fn drop(&mut self) { unsafe { sys::av_frame_free(&mut self.0) } } }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pixels {
    /// Brightness, then blue and red side by side at half the size.
    Nv12,
    /// The same with ten bits, in the upper bits of sixteen.
    P010,
    /// Red, green, blue and see-through, eight bits each, not multiplied.
    Rgba,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Curve { Sdr, Pq, Hlg }

/// A picture ready for the graphics card.
#[derive(Clone)]
pub struct Frame { pub raw: Arc<Raw>, pub t: i64, pub long: i64, pub w: usize, pub h: usize, pub pixels: Pixels, pub full: bool, /// 601, 709 or 2020
    pub matrix: u16, pub curve: Curve }
impl Frame {
    pub fn plane(&self, n: usize) -> (&[u8], usize) {
        let f = self.raw.get();
        let rows = if n == 0 { self.h } else { self.h.div_ceil(2) };
        let s = self.raw.stride(n);
        let wide = match self.pixels { Pixels::Nv12 => self.w.div_ceil(if n == 0 { 1 } else { 2 }) * (n + 1), Pixels::P010 => self.w.div_ceil(if n == 0 { 1 } else { 2 }) * (n + 1) * 2, Pixels::Rgba => self.w * 4 };
        unsafe { (std::slice::from_raw_parts(f.data[n], s * (rows - 1) + wide), s) }
    }
    pub fn bytes(&self) -> usize { self.w * self.h * match self.pixels { Pixels::Nv12 => 3, Pixels::P010 => 6, Pixels::Rgba => 8 } / 2 }
}
