use crate::*;
use std::ptr::{null, null_mut};

/// Turns single pictures of a camera into the kind that encoders take: JPEG, or rows of YUYV.
pub struct Still { ctx: *mut sys::AVCodecContext, sws: *mut sys::SwsContext, pub w: usize, pub h: usize }
unsafe impl Send for Still {}
impl Still {
    pub fn new(w: usize, h: usize) -> Result<Still> {
        unsafe {
            let d = sys::avcodec_find_decoder(sys::AV_CODEC_ID_MJPEG);
            if d.is_null() { return err("not built in"); }
            let s = Still { ctx: sys::avcodec_alloc_context3(d), sws: null_mut(), w, h };
            (*s.ctx).thread_count = 1;
            ok(sys::avcodec_open2(s.ctx, d, null_mut()))?;
            Ok(s)
        }
    }
    unsafe fn turn(&mut self, f: &Raw, full: bool) -> Result<Raw> {
        unsafe {
            let a = &*f.ptr();
            self.sws = sys::sws_getCachedContext(self.sws, a.width, a.height, a.format as _, self.w as i32, self.h as i32, sys::AV_PIX_FMT_NV12, sys::SWS_BILINEAR as i32, null_mut(), null_mut(), null());
            if self.sws.is_null() { return err("this camera's colours are unknown"); }
            let (from, to) = (sys::sws_getCoefficients(sys::SWS_CS_ITU601 as i32), sys::sws_getCoefficients(sys::SWS_CS_ITU709 as i32));
            sys::sws_setColorspaceDetails(self.sws, from, full as i32, to, 0, 0, 1 << 16, 1 << 16);
            let o = Raw::picture(sys::AV_PIX_FMT_NV12 as i32, self.w, self.h)?;
            let b = &*o.ptr();
            ok(sys::sws_scale(self.sws, a.data.as_ptr().cast(), a.linesize.as_ptr(), 0, a.height, b.data.as_ptr().cast(), b.linesize.as_ptr()))?;
            Ok(o)
        }
    }
    pub fn jpeg(&mut self, d: &[u8]) -> Result<Raw> {
        unsafe {
            let p = Packet::new();
            ok(sys::av_new_packet(p.0, d.len() as i32))?;
            std::ptr::copy_nonoverlapping(d.as_ptr(), (*p.0).data, d.len());
            ok(sys::avcodec_send_packet(self.ctx, p.0))?;
            let f = Raw::new();
            ok(sys::avcodec_receive_frame(self.ctx, f.ptr()))?;
            // Old names for formats that use all 256 steps.
            (*f.ptr()).format = match (*f.ptr()).format { x if x == sys::AV_PIX_FMT_YUVJ420P as i32 => sys::AV_PIX_FMT_YUV420P as i32, x if x == sys::AV_PIX_FMT_YUVJ422P as i32 => sys::AV_PIX_FMT_YUV422P as i32, x if x == sys::AV_PIX_FMT_YUVJ444P as i32 => sys::AV_PIX_FMT_YUV444P as i32, x => x };
            self.turn(&f, true)
        }
    }
    pub fn yuyv(&mut self, d: &[u8], w: usize, h: usize, stride: usize) -> Result<Raw> {
        if d.len() < stride * (h - 1) + w * 2 { return err("the camera sent half a picture"); }
        let mut f = Raw::picture(sys::AV_PIX_FMT_YUYV422 as i32, w, h)?;
        let s = f.stride(0);
        for (o, i) in f.plane_mut(0, h).chunks_mut(s).zip(d.chunks(stride)) { o[..w * 2].copy_from_slice(&i[..w * 2]); }
        unsafe { self.turn(&f, false) }
    }
}
impl Drop for Still { fn drop(&mut self) { unsafe { sys::avcodec_free_context(&mut self.ctx); sys::sws_freeContext(self.sws); } } }
