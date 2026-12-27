use crate::*;
use std::sync::{Mutex, OnceLock};

/// A graphics card that can read and write video.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Card { Cuda, D3d11, Vulkan }
impl Card {
    pub(crate) fn kind(self) -> sys::AVHWDeviceType { match self { Card::Cuda => sys::AV_HWDEVICE_TYPE_CUDA, Card::D3d11 => sys::AV_HWDEVICE_TYPE_D3D11VA, Card::Vulkan => sys::AV_HWDEVICE_TYPE_VULKAN } }
    pub(crate) fn pixels(self) -> i32 { (match self { Card::Cuda => sys::AV_PIX_FMT_CUDA, Card::D3d11 => sys::AV_PIX_FMT_D3D11, Card::Vulkan => sys::AV_PIX_FMT_VULKAN }) as i32 }
}
pub struct Buf(pub *mut sys::AVBufferRef);
unsafe impl Send for Buf {}
unsafe impl Sync for Buf {}
impl Buf { pub fn again(&self) -> *mut sys::AVBufferRef { unsafe { sys::av_buffer_ref(self.0) } } }
impl Drop for Buf { fn drop(&mut self) { unsafe { sys::av_buffer_unref(&mut self.0) } } }

/// The card, opened once for the whole program. An error stays, so nobody tries again and again.
pub fn card(k: Card) -> Result<&'static Buf> {
    static ALL: [OnceLock<Result<Buf>>; 3] = [const { OnceLock::new() }; 3];
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    ALL[k as usize].get_or_init(|| unsafe {
        let mut b = std::ptr::null_mut();
        // A laptop has two cards on Windows; the NVIDIA one writes video best.
        if k == Card::D3d11 {
            let mut o = std::ptr::null_mut();
            sys::av_dict_set(&mut o, c"vendor_id".as_ptr(), c"0x10de".as_ptr(), 0);
            let r = sys::av_hwdevice_ctx_create(&mut b, k.kind(), std::ptr::null(), o, 0);
            sys::av_dict_free(&mut o);
            if r >= 0 { return Ok(Buf(b)); }
            b = std::ptr::null_mut();
        }
        ok(sys::av_hwdevice_ctx_create(&mut b, k.kind(), std::ptr::null(), std::ptr::null_mut(), 0))?;
        Ok(Buf(b))
    }).as_ref().map_err(|e| e.clone())
}
/// Which cards are worth trying here, best first.
pub fn cards() -> &'static [Card] { if cfg!(windows) { &[Card::D3d11] } else { &[Card::Cuda, Card::Vulkan] } }

/// What FFmpeg keeps with an NVIDIA card. The first two fields of AVCUDADeviceContext.
#[repr(C)]
pub struct CudaParts { pub context: *mut std::ffi::c_void, pub stream: *mut std::ffi::c_void }
/// The same for Direct3D 11.
#[repr(C)]
pub struct D3dParts { pub device: *mut std::ffi::c_void, pub context: *mut std::ffi::c_void, pub video_device: *mut std::ffi::c_void, pub video_context: *mut std::ffi::c_void, pub lock: Option<unsafe extern "C" fn(*mut std::ffi::c_void)>, pub unlock: Option<unsafe extern "C" fn(*mut std::ffi::c_void)>, pub lock_ctx: *mut std::ffi::c_void }
impl Buf {
    /// # Safety
    /// The type must be the one that FFmpeg uses for this card.
    pub unsafe fn parts<T>(&self) -> &T { unsafe { let d = (*self.0).data as *const sys::AVHWDeviceContext; &*((*d).hwctx as *const T) } }
}
/// Pictures that live on the card, for an encoder.
pub struct Pool { pub ctx: Buf }
impl Pool {
    pub fn new(card: &Buf, k: Card, w: usize, h: usize, count: i32) -> Result<Pool> {
        unsafe {
            let b = sys::av_hwframe_ctx_alloc(card.0);
            if b.is_null() { return err("no memory"); }
            let b = Buf(b);
            let f = (*b.0).data as *mut sys::AVHWFramesContext;
            (*f).format = k.pixels() as _;
            (*f).sw_format = sys::AV_PIX_FMT_NV12;
            (*f).width = w as i32;
            (*f).height = h as i32;
            (*f).initial_pool_size = count;
            // The first fields of AVD3D11VAFramesContext: the texture, what it is bound to, other flags. 0x20 lets us draw into it.
            #[repr(C)]
            struct Bind { texture: *mut std::ffi::c_void, bind: u32, other: u32 }
            if k == Card::D3d11 { (*((*f).hwctx as *mut Bind)).bind = 0x20; }
            ok(sys::av_hwframe_ctx_init(b.0))?;
            Ok(Pool { ctx: b })
        }
    }
    pub fn take(&self) -> Result<Raw> { let f = Raw::new(); unsafe { ok(sys::av_hwframe_get_buffer(self.ctx.0, f.0, 0))?; } Ok(f) }
}
