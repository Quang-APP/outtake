//! The camera through Media Foundation, which speaks every camera's language and gives us the encoder's colours.
use crate::cam::Seen;
use outtake_ff::{Raw, sys};
use std::{any::Any, ffi::c_void, mem::transmute, ptr::null_mut, sync::{Arc, OnceLock, atomic::{AtomicBool, Ordering::Relaxed}, mpsc}};
use windows::Win32::{Media::MediaFoundation::*, System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree}, System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW}};
use windows_core::{HRESULT, Interface, PWSTR, s, w};

fn say(e: windows_core::Error) -> String { e.message() }
/// Media Foundation, only asked for when a camera is wanted: some kinds of Windows come without it.
struct Mf { start: unsafe extern "system" fn(u32, u32) -> HRESULT, attributes: unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT, kind: unsafe extern "system" fn(*mut *mut c_void) -> HRESULT, devices: unsafe extern "system" fn(*mut c_void, *mut *mut Option<IMFActivate>, *mut u32) -> HRESULT, reader: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT }
fn mf() -> windows_core::Result<&'static Mf> {
    static MF: OnceLock<windows_core::Result<Mf>> = OnceLock::new();
    MF.get_or_init(|| unsafe {
        let f = |dll, name| -> windows_core::Result<_> { GetProcAddress(LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?, name).ok_or_else(windows_core::Error::from_thread) };
        Ok(Mf { start: transmute(f(w!("mfplat.dll"), s!("MFStartup"))?), attributes: transmute(f(w!("mfplat.dll"), s!("MFCreateAttributes"))?), kind: transmute(f(w!("mfplat.dll"), s!("MFCreateMediaType"))?), devices: transmute(f(w!("mf.dll"), s!("MFEnumDeviceSources"))?), reader: transmute(f(w!("mfreadwrite.dll"), s!("MFCreateSourceReaderFromMediaSource"))?) })
    }).as_ref().map_err(|e| e.clone())
}
impl Mf {
    unsafe fn attributes(&self) -> windows_core::Result<IMFAttributes> { unsafe { let mut p = null_mut(); (self.attributes)(&mut p, 1).ok()?; Ok(IMFAttributes::from_raw(p)) } }
}
unsafe fn all() -> windows_core::Result<Vec<(IMFActivate, String, String)>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mf = mf()?;
        (mf.start)(MF_VERSION, MFSTARTUP_LITE).ok()?;
        let a = mf.attributes()?;
        a.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut p, mut n) = (std::ptr::null_mut(), 0);
        (mf.devices)(a.as_raw(), &mut p, &mut n).ok()?;
        let mut v = vec![];
        for i in 0..n as usize {
            let Some(d) = std::ptr::read(p.add(i)) else { continue };
            let text = |k| { let (mut s, mut l) = (PWSTR::null(), 0); if d.GetAllocatedString(k, &mut s, &mut l).is_err() { return String::new(); } let t = s.to_string().unwrap_or_default(); CoTaskMemFree(Some(s.0.cast())); t };
            let (id, name) = (text(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK), text(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME));
            v.push((d, id, name));
        }
        CoTaskMemFree(Some(p.cast()));
        Ok(v)
    }
}
pub fn list() -> Vec<(String, String)> { unsafe { all() }.unwrap_or_default().into_iter().map(|c| (c.1, c.2)).collect() }
pub fn open(id: &str, seen: Seen, stop: Arc<AtomicBool>) -> Result<(usize, usize, Box<dyn Any + Send>), String> {
    let (tx, rx) = mpsc::channel();
    let id = id.to_string();
    std::thread::Builder::new().name("lens".into()).spawn(move || if let Err(e) = unsafe { work(&id, seen, &stop, &tx) } { let _ = tx.send(Err(e)); }).map_err(|e| e.to_string())?;
    let (w, h) = rx.recv().map_err(|_| "The camera is gone")??;
    Ok((w, h, Box::new(())))
}
const FIRST: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
unsafe fn work(id: &str, seen: Seen, stop: &AtomicBool, tx: &mpsc::Sender<Result<(usize, usize), String>>) -> Result<(), String> {
    unsafe {
        let v = all().map_err(say)?;
        let d = &v.iter().find(|c| c.1 == id).or(v.first()).ok_or("No camera is connected")?.0;
        let source: IMFMediaSource = d.ActivateObject().map_err(|_| "The camera is used by another program")?;
        let mf = mf().map_err(say)?;
        let a = mf.attributes().map_err(say)?;
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(say)?;
        let mut r = null_mut();
        (mf.reader)(source.as_raw(), a.as_raw(), &mut r).ok().map_err(say)?;
        let r = IMFSourceReader::from_raw(r);
        // The size nearest to 1280 × 720 that comes 30 times a second.
        let mut best: Option<(i64, IMFMediaType, u32, u32)> = None;
        for i in 0.. {
            let Ok(t) = r.GetNativeMediaType(FIRST, i) else { break };
            let (Ok(s), Ok(f)) = (t.GetUINT64(&MF_MT_FRAME_SIZE), t.GetUINT64(&MF_MT_FRAME_RATE)) else { continue };
            let (w, h, f) = ((s >> 32) as u32, s as u32, (f >> 32) as f64 / (f as u32).max(1) as f64);
            let bad = (h as i64 - 720).abs() + (w as i64 - 1280).abs() / 4 + if f < 25.0 { 5000 } else { (f as i64 - 30) / 10 };
            if best.as_ref().is_none_or(|b| bad < b.0) { best = Some((bad, t, w, h)); }
        }
        let (_, t, w, h) = best.ok_or("This camera speaks a language I don't know")?;
        r.SetCurrentMediaType(FIRST, None, &t).map_err(say)?;
        let mut o = null_mut();
        (mf.kind)(&mut o).ok().map_err(say)?;
        let o = IMFMediaType::from_raw(o);
        o.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(say)?;
        o.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).map_err(say)?;
        o.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64).map_err(say)?;
        r.SetCurrentMediaType(FIRST, None, &o).map_err(say)?;
        let (w, h) = (w as usize & !1, h as usize & !1);
        let _ = tx.send(Ok((w, h)));
        while !stop.load(Relaxed) {
            let (mut flags, mut s) = (0, None);
            r.ReadSample(FIRST, 0, None, Some(&mut flags), None, Some(&mut s)).map_err(say)?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { break; }
            let Some(s) = s else { continue };
            let b = s.ConvertToContiguousBuffer().map_err(say)?;
            let (mut p, mut len) = (std::ptr::null_mut(), 0);
            b.Lock(&mut p, None, Some(&mut len)).map_err(say)?;
            let d = std::slice::from_raw_parts(p, len as usize);
            // Rows may be padded; the size of the whole tells by how much.
            let row = d.len() * 2 / (h * 3);
            if row >= w && let Ok(mut raw) = Raw::picture(sys::AV_PIX_FMT_NV12 as i32, w, h) {
                for (n, rows, from) in [(0, h, 0), (1, h / 2, row * h)] { let st = raw.stride(n); for (o, i) in raw.plane_mut(n, rows).chunks_mut(st).zip(d[from..].chunks(row)) { let k = w.min(i.len()); o[..k].copy_from_slice(&i[..k]); } }
                *seen.lock().unwrap() = Some(Arc::new(raw));
            }
            let _ = b.Unlock();
        }
        let _ = source.Shutdown();
        Ok(())
    }
}
