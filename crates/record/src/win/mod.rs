//! Pictures of a Windows desktop. Windows itself hands them over on the graphics card (Windows.Graphics.Capture); the card turns them
//! into the encoder's colours, so that they never pass through memory. Where that doesn't work: through memory, and at last the old way.
pub mod cam;
pub mod keys;
use crate::{cpu::{Arrow, Mill, Pixels}, run::log, *};
use outtake_ff::{Card, D3dParts, Pool, card};
use std::{ffi::c_void, mem::ManuallyDrop, sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc}, time::Duration};
use windows::{Foundation::TypedEventHandler, Graphics::{Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession}, DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat}, SizeInt32},
    Win32::{Foundation::{HMODULE, HWND, LPARAM, POINT, RECT}, Graphics::{Direct3D::*, Direct3D11::*, Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute}, Dxgi::{Common::*, IDXGIDevice}, Gdi::*},
    System::{Threading::GetCurrentProcessId, WinRT::{Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess}, Graphics::Capture::IGraphicsCaptureItemInterop, RO_INIT_MULTITHREADED, RoInitialize}}, UI::WindowsAndMessaging::*}};
use windows_core::{BOOL, Interface};

fn say(e: windows_core::Error) -> String { e.message() }
fn screens() -> Vec<(HMONITOR, RECT)> {
    unsafe extern "system" fn one(m: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> BOOL { unsafe { (*(l.0 as *mut Vec<(HMONITOR, RECT)>)).push((m, *r)); } true.into() }
    let mut v: Vec<(HMONITOR, RECT)> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(one), LPARAM(&raw mut v as isize)); }
    // The main one lies at zero and comes first.
    v.sort_by_key(|m| (m.1.left != 0 || m.1.top != 0, m.1.left));
    v
}
pub fn places() -> Vec<Place> {
    let mut v: Vec<Place> = screens().iter().enumerate().map(|(i, (_, r))| Place { source: Source::Screen(i as u64), name: (i + 1).to_string(), w: (r.right - r.left) as u32, h: (r.bottom - r.top) as u32 }).collect();
    unsafe extern "system" fn one(w: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let v = &mut *(l.0 as *mut Vec<Place>);
            let mut pid = 0;
            GetWindowThreadProcessId(w, Some(&mut pid));
            let style = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32;
            if pid == GetCurrentProcessId() || !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() || style & WS_EX_TOOLWINDOW.0 != 0 || GetWindow(w, GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return true.into(); }
            let mut hidden = 0u32;
            let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&raw mut hidden).cast(), 4);
            let mut t = [0u16; 200];
            let n = GetWindowTextW(w, &mut t) as usize;
            let r = lies(w);
            if hidden != 0 || n == 0 || r.right - r.left < 64 || r.bottom - r.top < 64 { return true.into(); }
            v.push(Place { source: Source::Window(w.0 as u64), name: String::from_utf16_lossy(&t[..n]), w: (r.right - r.left) as u32, h: (r.bottom - r.top) as u32 });
        }
        true.into()
    }
    unsafe { let _ = EnumWindows(Some(one), LPARAM(&raw mut v as isize)); }
    v
}
/// Where a window is seen, without its invisible borders.
fn lies(w: HWND) -> RECT { unsafe { let mut r = RECT::default(); if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32).is_err() || r.right <= r.left { let _ = GetWindowRect(w, &mut r); } r } }

struct End(Arc<AtomicBool>, Option<std::thread::JoinHandle<()>>);
impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); if let Some(j) = self.1.take() { let _ = j.join(); } } }
#[derive(Clone, Copy)]
struct What { window: bool, id: u64 }
impl What {
    fn hwnd(self) -> HWND { HWND(self.id as *mut c_void) }
    fn rect(self) -> Option<RECT> { if self.window { unsafe { IsWindow(Some(self.hwnd())).as_bool().then(|| lies(self.hwnd())) } } else { let s = screens(); s.get(self.id as usize).or(s.first()).map(|s| s.1) } }
    /// Where the pointer is on it, 0 to 1.
    fn pointer(self, crop: Option<[u32; 4]>) -> Option<(f32, f32)> {
        let r = self.rect()?;
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p).ok()?; }
        if p.x < r.left || p.y < r.top || p.x >= r.right || p.y >= r.bottom { return None; }
        let [x, y, w, h] = Mill::part(crop, (r.right - r.left) as usize, (r.bottom - r.top) as usize);
        Some((((p.x - r.left - x as i32) as f32 / w as f32).clamp(0.0, 1.0), ((p.y - r.top - y as i32) as f32 / h as f32).clamp(0.0, 1.0)))
    }
}
pub fn start(window: bool, id: u64, p: Plan, sink: Arc<dyn Sink>) -> Result<Running, String> {
    let what = What { window, id };
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let s = stop.clone();
    let join = std::thread::Builder::new().name("screen".into()).spawn(move || {
        unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
        if std::env::var_os("OUTTAKE_GDI").is_none() {
            match modern(what, &p, &*sink, &s, &tx) { Ok(()) => return, Err(e) => log(&format!("the new way to see the screen: {e}")) }
        }
        if s.load(Relaxed) { return; }
        if let Err(e) = old(what, &p, &*sink, &s, &tx) { let _ = tx.send(Err(e.clone())); sink.gone(e); }
    }).map_err(|e| e.to_string())?;
    let end = End(stop, Some(join));
    match rx.recv_timeout(Duration::from_secs(8)) { Ok(Ok(())) => Ok(Running(Box::new(end))), Ok(Err(e)) => Err(e), Err(_) => Err("Windows doesn't show the screen".into()) }
}

/// Makes the card turn a picture into the encoder's colours and size.
struct Turn { video: ID3D11VideoDevice, ctx: ID3D11VideoContext, list: ID3D11VideoProcessorEnumerator, unit: ID3D11VideoProcessor, from: (u32, u32), w: u32, h: u32 }
impl Turn {
    fn new(d: &ID3D11Device, c: &ID3D11DeviceContext, from: (u32, u32), w: u32, h: u32) -> windows_core::Result<Turn> {
        unsafe {
            let video: ID3D11VideoDevice = d.cast()?;
            let ctx: ID3D11VideoContext = c.cast()?;
            let rate = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
            let want = D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: rate, InputWidth: from.0, InputHeight: from.1, OutputFrameRate: rate, OutputWidth: w, OutputHeight: h, Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL };
            let list = video.CreateVideoProcessorEnumerator(&want)?;
            if list.CheckVideoProcessorFormat(DXGI_FORMAT_NV12)? & D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT.0 as u32 == 0 || list.CheckVideoProcessorFormat(DXGI_FORMAT_B8G8R8A8_UNORM)? & D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_INPUT.0 as u32 == 0 { return Err(windows_core::Error::new(windows::Win32::Foundation::E_NOTIMPL, "this card can't turn colours")); }
            let unit = video.CreateVideoProcessor(&list, 0)?;
            // In: every step of red, green and blue. Out: 16 to 235, by the rule for HD.
            ctx.VideoProcessorSetStreamColorSpace(&unit, 0, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 });
            ctx.VideoProcessorSetOutputColorSpace(&unit, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 << 2 | 1 << 4 });
            ctx.VideoProcessorSetStreamFrameFormat(&unit, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            // No "improving" by the driver.
            ctx.VideoProcessorSetStreamAutoProcessingMode(&unit, 0, false);
            ctx.VideoProcessorSetOutputBackgroundColor(&unit, false, &D3D11_VIDEO_COLOR { Anonymous: D3D11_VIDEO_COLOR_0 { RGBA: D3D11_VIDEO_COLOR_RGBA { R: 0.0, G: 0.0, B: 0.0, A: 1.0 } } });
            Ok(Turn { video, ctx, list, unit, from, w, h })
        }
    }
    fn go(&self, from: &ID3D11Texture2D, part: [usize; 4], to: &ID3D11Texture2D, slice: u32) -> windows_core::Result<()> {
        unsafe {
            let mut i = None;
            self.video.CreateVideoProcessorInputView(from, &self.list, &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 } } }, Some(&mut i))?;
            let mut o = None;
            self.video.CreateVideoProcessorOutputView(to, &self.list, &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2DARRAY, Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2DArray: D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 } } }, Some(&mut o))?;
            let [x, y, cw, ch] = part.map(|v| v as i32);
            let k = (self.w as f64 / cw as f64).min(self.h as f64 / ch as f64);
            let (fw, fh) = (((cw as f64 * k).round() as i32).min(self.w as i32), ((ch as f64 * k).round() as i32).min(self.h as i32));
            let (ox, oy) = ((self.w as i32 - fw) / 2 & !1, (self.h as i32 - fh) / 2 & !1);
            self.ctx.VideoProcessorSetStreamSourceRect(&self.unit, 0, true, Some(&RECT { left: x, top: y, right: x + cw, bottom: y + ch }));
            self.ctx.VideoProcessorSetStreamDestRect(&self.unit, 0, true, Some(&RECT { left: ox, top: oy, right: ox + fw, bottom: oy + fh }));
            let mut s = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(i), ..Default::default() };
            let r = self.ctx.VideoProcessorBlt(&self.unit, o.as_ref().unwrap(), 0, std::slice::from_ref(&s));
            ManuallyDrop::drop(&mut s.pInputSurface);
            r
        }
    }
}
/// Keeps FFmpeg out of the card's one list of orders while we use it.
struct Lock<'a>(&'a D3dParts);
impl<'a> Lock<'a> { fn new(p: &'a D3dParts) -> Lock<'a> { if let Some(f) = p.lock { unsafe { f(p.lock_ctx) } } Lock(p) } }
impl Drop for Lock<'_> { fn drop(&mut self) { if let Some(f) = self.0.unlock { unsafe { f(self.0.lock_ctx) } } } }

fn modern(what: What, p: &Plan, sink: &dyn Sink, stop: &AtomicBool, tx: &mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    unsafe {
        if !GraphicsCaptureSession::IsSupported().map_err(say)? { return Err("this Windows is too old for it".into()); }
        // The encoder's own card, so that nothing has to be carried over.
        let ff = if p.card == Some(Card::D3d11) { card(Card::D3d11).ok() } else { None };
        let parts: Option<&'static D3dParts> = ff.map(|b| b.parts());
        let (dev, ctx) = match parts {
            Some(x) => (ID3D11Device::from_raw_borrowed(&x.device).ok_or("no card")?.clone(), ID3D11DeviceContext::from_raw_borrowed(&x.context).ok_or("no card")?.clone()),
            None => { let (mut d, mut c) = (None, None); D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c)).map_err(say)?; (d.unwrap(), c.unwrap()) }
        };
        let rt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>().map_err(say)?).map_err(say)?.cast().map_err(say)?;
        let make: IGraphicsCaptureItemInterop = windows_core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(say)?;
        let item: GraphicsCaptureItem = if what.window { make.CreateForWindow(what.hwnd()) } else { let s = screens(); make.CreateForMonitor(s.get(what.id as usize).or(s.first()).ok_or("no screen")?.0) }.map_err(say)?;
        let mut size = item.Size().map_err(say)?;
        let form = DirectXPixelFormat::B8G8R8A8UIntNormalized;
        let frames = Direct3D11CaptureFramePool::CreateFreeThreaded(&rt, form, 3, size).map_err(say)?;
        let session = frames.CreateCaptureSession(&item).map_err(say)?;
        let _ = session.SetIsCursorCaptureEnabled(p.pointer);
        // The yellow frame round what is recorded: newer Windows lets us leave it out.
        let _ = session.SetIsBorderRequired(false);
        let (ring, bell) = mpsc::sync_channel::<bool>(4);
        let r = ring.clone();
        frames.FrameArrived(&TypedEventHandler::new(move |_, _| { let _ = r.try_send(true); Ok(()) })).map_err(say)?;
        item.Closed(&TypedEventHandler::new(move |_, _| { let _ = ring.try_send(false); Ok(()) })).map_err(say)?;
        let [_, _, cw, ch] = Mill::part(p.crop, size.Width as usize, size.Height as usize);
        let (w, h) = fit(cw as u32, ch as u32, p.high);
        // The card turns the colours by itself, if it can.
        let mut turn = None;
        let mut pool = None;
        if let Some(b) = ff { match Turn::new(&dev, &ctx, (size.Width as u32, size.Height as u32), w as u32, h as u32) { Err(e) => log(&format!("colours on the card: {}", e.message())), Ok(t) => match Pool::new(b, Card::D3d11, w, h, 0) { Err(e) => log(&format!("pictures on the card: {}", e.0)), Ok(x) => { turn = Some(t); pool = Some(Arc::new(x)); } } } }
        session.StartCapture().map_err(say)?;
        // The first picture shows whether it really works.
        if bell.recv_timeout(Duration::from_secs(3)) != Ok(true) { return Err("no picture came".into()); }
        let mut mill = Mill::new(w, h, p.crop);
        let mut still: Option<(ID3D11Texture2D, u32, u32)> = None;
        let mut told = false;
        let gap = Duration::from_secs_f64(0.8 / p.fps as f64);
        let mut last = Instant::now() - gap;
        while !stop.load(Relaxed) {
            if told { match bell.recv_timeout(Duration::from_millis(200)) { Ok(true) => {}, Ok(false) => { sink.gone("The window was closed".into()); return Ok(()); } Err(_) => { if what.window && what.rect().is_none() { sink.gone("The window was closed".into()); return Ok(()); } continue; } } }
            // No more than are wanted; the newest one counts.
            let left = gap.saturating_sub(last.elapsed());
            if !left.is_zero() { std::thread::sleep(left); }
            let mut f = None;
            while let Ok(n) = frames.TryGetNextFrame() { f = Some(n); }
            let Some(f) = f else { continue };
            last = Instant::now();
            let now = f.ContentSize().map_err(say)?;
            if now != size && now.Width > 0 && now.Height > 0 {
                drop(f);
                size = now;
                frames.Recreate(&rt, form, 3, SizeInt32 { Width: size.Width, Height: size.Height }).map_err(say)?;
                still = None;
                continue;
            }
            let from: ID3D11Texture2D = f.Surface().map_err(say)?.cast::<IDirect3DDxgiInterfaceAccess>().map_err(say)?.GetInterface().map_err(say)?;
            let (sw, sh) = (size.Width as usize, size.Height as usize);
            let raw = if let (Some(t), Some(p2)) = (&mut turn, &pool) {
                if t.from != (sw as u32, sh as u32) { match Turn::new(&dev, &ctx, (sw as u32, sh as u32), w as u32, h as u32) { Ok(n) => *t = n, Err(e) => { sink.gone(e.message()); return Ok(()); } } }
                let raw = p2.take().map_err(|e| e.0)?;
                let (to, slice) = { let a = &*raw.ptr(); (a.data[0] as *mut c_void, a.data[1] as usize as u32) };
                let to = ID3D11Texture2D::from_raw_borrowed(&to).ok_or("no texture")?;
                let _l = parts.map(Lock::new);
                if let Err(e) = t.go(&from, Mill::part(p.crop, sw, sh), to, slice) { if told { sink.gone(e.message()); return Ok(()); } log(&format!("turning on the card: {}", e.message())); turn = None; pool = None; let _ = bell.recv_timeout(Duration::from_millis(100)); drop(_l); by_memory(&dev, &ctx, &from, &mut still, sw, sh, &mut mill)? } else { raw }
            } else { let _l = parts.map(Lock::new); by_memory(&dev, &ctx, &from, &mut still, sw, sh, &mut mill)? };
            if !told { told = true; sink.ready(Ready { w, h, pool: pool.clone(), way: if pool.is_some() { "straight from the card to its encoder" } else { "from the card through memory" }.into() }); let _ = tx.send(Ok(())); }
            sink.shot(Shot { raw: Arc::new(raw), at: last, pointer: what.pointer(p.crop) });
        }
        let _ = session.Close();
        let _ = frames.Close();
        Ok(())
    }
}
unsafe fn by_memory(dev: &ID3D11Device, ctx: &ID3D11DeviceContext, from: &ID3D11Texture2D, still: &mut Option<(ID3D11Texture2D, u32, u32)>, w: usize, h: usize, mill: &mut Mill) -> Result<outtake_ff::Raw, String> {
    unsafe {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        from.GetDesc(&mut d);
        if still.as_ref().is_none_or(|s| (s.1, s.2) != (d.Width, d.Height)) {
            let mut t = None;
            dev.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, MipLevels: 1, ArraySize: 1, ..d }, None, Some(&mut t)).map_err(say)?;
            *still = Some((t.unwrap(), d.Width, d.Height));
        }
        let t = &still.as_ref().unwrap().0;
        ctx.CopyResource(t, from);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(t, 0, D3D11_MAP_READ, 0, Some(&mut m)).map_err(say)?;
        let (w, h) = (w.min(d.Width as usize), h.min(d.Height as usize));
        let r = mill.turn(Pixels { data: std::slice::from_raw_parts(m.pData.cast(), m.RowPitch as usize * h), stride: m.RowPitch as usize, w, h, red: false }, None);
        ctx.Unmap(t, 0);
        r
    }
}
/// The old way, that every Windows knows: copying the desktop with the processor.
fn old(what: What, p: &Plan, sink: &dyn Sink, stop: &AtomicBool, tx: &mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    unsafe {
        let r = what.rect().ok_or("That window is gone")?;
        let (sw, sh) = ((r.right - r.left).max(16) as usize, (r.bottom - r.top).max(16) as usize);
        let [_, _, cw, ch] = Mill::part(p.crop, sw, sh);
        let (w, h) = fit(cw as u32, ch as u32, p.high);
        let desk = GetDC(None);
        let mem = CreateCompatibleDC(Some(desk));
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: sw as i32, biHeight: -(sh as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let map = CreateDIBSection(Some(desk), &info, DIB_RGB_COLORS, &mut bits, None, 0).map_err(say)?;
        let was = SelectObject(mem, map.into());
        sink.ready(Ready { w, h, pool: None, way: "the old way, through memory".into() });
        let _ = tx.send(Ok(()));
        let mut mill = Mill::new(w, h, p.crop);
        let begun = Instant::now();
        let mut n = 0u64;
        while !stop.load(Relaxed) {
            let Some(r) = what.rect() else { sink.gone("The window was closed".into()); break };
            if BitBlt(mem, 0, 0, sw as i32, sh as i32, Some(desk), r.left, r.top, SRCCOPY).is_ok() {
                if p.pointer {
                    let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
                    let mut i = ICONINFO::default();
                    if GetCursorInfo(&mut c).is_ok() && c.flags == CURSOR_SHOWING && GetIconInfo(c.hCursor.into(), &mut i).is_ok() {
                        let _ = DrawIconEx(mem, c.ptScreenPos.x - r.left - i.xHotspot as i32, c.ptScreenPos.y - r.top - i.yHotspot as i32, c.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
                        let _ = DeleteObject(i.hbmMask.into());
                        let _ = DeleteObject(i.hbmColor.into());
                    }
                }
                let _ = GdiFlush();
                match mill.turn(Pixels { data: std::slice::from_raw_parts(bits.cast(), sw * sh * 4), stride: sw * 4, w: sw, h: sh, red: false }, None::<&Arrow>) { Ok(r) => sink.shot(Shot { raw: Arc::new(r), at: Instant::now(), pointer: what.pointer(p.crop) }), Err(e) => log(&e) }
            }
            n += 1;
            let due = begun + Duration::from_secs_f64(n as f64 / p.fps as f64);
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() { n = (begun.elapsed().as_secs_f64() * p.fps as f64) as u64; } else { std::thread::sleep(left); }
        }
        SelectObject(mem, was);
        let _ = DeleteObject(map.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, desk);
        Ok(())
    }
}
/// The screen that the pointer is on: width, height, its dots, and where it begins.
pub fn still() -> Result<(usize, usize, Vec<u8>, i32, i32), String> {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut i).as_bool() { return Err("There is no screen".into()); }
        let r = i.rcMonitor;
        let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        let desk = GetDC(None);
        let mem = CreateCompatibleDC(Some(desk));
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let map = CreateDIBSection(Some(desk), &info, DIB_RGB_COLORS, &mut bits, None, 0).map_err(say)?;
        let was = SelectObject(mem, map.into());
        let ok = BitBlt(mem, 0, 0, w as i32, h as i32, Some(desk), r.left, r.top, SRCCOPY | CAPTUREBLT);
        let _ = GdiFlush();
        let v = std::slice::from_raw_parts(bits.cast::<u8>(), w * h * 4).to_vec();
        SelectObject(mem, was);
        let _ = DeleteObject(map.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, desk);
        ok.map_err(say)?;
        Ok((w, h, v, r.left, r.top))
    }
}
/// Puts a picture on the clipboard, in the two ways that programs ask for.
pub fn copy(i: &crate::still::Image) -> Result<(), String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::{DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData}, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock}};
    let png = i.png()?;
    let mut dib: Vec<u8> = vec![];
    let head = [40u32, i.w as u32, i.h as u32, 1 | (24 << 16), 0, 0, 0, 0, 0, 0];
    for x in head { dib.extend(x.to_le_bytes()); }
    // From the lowest line up, each filled to whole words.
    for y in (0..i.h).rev() { for p in i.rgba[y * i.w * 4..(y + 1) * i.w * 4].chunks_exact(4) { dib.extend([p[2], p[1], p[0]]); } while !(dib.len() - 40).is_multiple_of(4) { dib.push(0); } }
    unsafe {
        let mut tries = 0;
        while OpenClipboard(None).is_err() { tries += 1; if tries > 20 { return Err("The clipboard is busy".into()); } std::thread::sleep(Duration::from_millis(25)); }
        let mut put = |format: u32, d: &[u8]| -> Result<(), String> {
            let g = GlobalAlloc(GMEM_MOVEABLE, d.len()).map_err(say)?;
            let to = GlobalLock(g);
            if to.is_null() { return Err("no memory".into()); }
            std::ptr::copy_nonoverlapping(d.as_ptr(), to.cast(), d.len());
            let _ = GlobalUnlock(g);
            SetClipboardData(format, Some(HANDLE(g.0))).map(|_| ()).map_err(say)
        };
        let r = EmptyClipboard().map_err(say).and_then(|_| put(8, &dib)).and_then(|_| put(RegisterClipboardFormatW(windows_core::w!("PNG")), &png));
        let _ = CloseClipboard();
        r
    }
}
