//! Sound on Windows, shared with all other programs.

use super::{Device, Gone, Hear, Play, Running, Steps, Whose, talks};
use std::sync::Mutex;
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToStringAlloc};
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, STGM_READ};
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HSTRING, Interface, PCWSTR, implement, w};

fn say(e: windows::core::Error) -> String { e.message() }
/// The parts of Windows used here want every thread to say hello and goodbye.
struct Com;
impl Com { fn new() -> Com { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } Com } }
impl Drop for Com { fn drop(&mut self) { unsafe { CoUninitialize() } } }
struct Event(HANDLE);
impl Drop for Event { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }
struct End(Arc<AtomicBool>);
impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); } }

fn all() -> windows::core::Result<IMMDeviceEnumerator> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } }
pub fn list(mic: bool) -> Result<Vec<Device>, String> {
    let _c = Com::new();
    unsafe {
        let l = all().and_then(|e| e.EnumAudioEndpoints(if mic { eCapture } else { eRender }, DEVICE_STATE_ACTIVE)).map_err(say)?;
        Ok((0..l.GetCount().map_err(say)?).filter_map(|i| {
            let d = l.Item(i).ok()?;
            let id = d.GetId().ok()?;
            let name = d.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()?;
            let s = PropVariantToStringAlloc(&name).ok()?;
            let r = Device { id: id.to_string().ok()?, name: s.to_string().ok()? };
            CoTaskMemFree(Some(id.0 as _));
            CoTaskMemFree(Some(s.0 as _));
            Some(r)
        }).collect())
    }
}
/// Never by the role "for talking": Windows then turns everything else down by 80 % for as long as a call lasts.
fn device(id: &str, mic: bool) -> windows::core::Result<IMMDevice> {
    unsafe { if id.is_empty() { all()?.GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, eConsole) } else { all()?.GetDevice(&HSTRING::from(id)) } }
}
/// Numbers with a point at 48 kHz; Windows turns that into whatever the device wants.
fn form(ch: u16) -> WAVEFORMATEX { WAVEFORMATEX { wFormatTag: 3, nChannels: ch, nSamplesPerSec: 48_000, nAvgBytesPerSec: 48_000 * 4 * ch as u32, nBlockAlign: 4 * ch, wBitsPerSample: 32, cbSize: 0 } }

/// Opens on the thread that then stays with the device, and tells how that went.
fn on_thread(name: &str, stop: Arc<AtomicBool>, body: impl FnOnce(&AtomicBool, &mut dyn FnMut()) -> Result<(), String> + Send + 'static, gone: Option<Gone>) -> Result<Running, String> {
    let (tx, rx) = mpsc::channel();
    let end = End(stop.clone());
    std::thread::Builder::new().name(name.into()).spawn(move || {
        let _c = Com::new();
        // The system gives threads of this kind their turn in time.
        let mut n = 0;
        let high = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut n) }.ok();
        let mut told = false;
        let r = body(&stop, &mut || { told = true; let _ = tx.send(Ok(())); });
        if let Some(h) = high { unsafe { let _ = AvRevertMmThreadCharacteristics(h); } }
        if let Err(e) = r { if !told { let _ = tx.send(Err(e)); } else if !stop.load(Relaxed) && let Some(g) = gone { g(e) } }
    }).map_err(|e| e.to_string())?;
    rx.recv().map_err(|_| "the sound device did not answer".to_string())??;
    Ok(Running(Box::new(end)))
}
const EASY: u32 = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

fn catch(c: &IAudioClient, flags: u32, ch: usize, stop: &AtomicBool, ready: &mut dyn FnMut(), f: &mut dyn FnMut(&[f32])) -> Result<(), String> {
    unsafe {
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 400_000, 0, &form(ch as u16), None).map_err(say)?;
        let e = Event(CreateEventW(None, false, false, None).map_err(say)?);
        c.SetEventHandle(e.0).map_err(say)?;
        let r: IAudioCaptureClient = c.GetService().map_err(say)?;
        c.Start().map_err(say)?;
        ready();
        let mut steps = Steps::new(480 * ch);
        while !stop.load(Relaxed) {
            let woke = WaitForSingleObject(e.0, 200) == WAIT_OBJECT_0;
            let _ = woke;
            while r.GetNextPacketSize().map_err(say)? > 0 {
                let (mut p, mut n, mut how) = (std::ptr::null_mut(), 0, 0);
                r.GetBuffer(&mut p, &mut n, &mut how, None, None).map_err(say)?;
                let k = n as usize * ch;
                if how & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() { steps.add((0..k).map(|_| 0.0), f); } else { steps.add(std::slice::from_raw_parts(p as *const f32, k).iter().copied(), f); }
                r.ReleaseBuffer(n).map_err(say)?;
            }
        }
        let _ = c.Stop();
        Ok(())
    }
}
pub fn record(id: &str, mut f: Hear, gone: Gone) -> Result<Running, String> {
    let id = id.to_string();
    on_thread("sound-mic", Default::default(), move |stop, ready| {
        let c: IAudioClient = device(&id, true).and_then(|d| unsafe { d.Activate(CLSCTX_ALL, None) }).map_err(|e| if e.code().0 as u32 == 0x8007_0005 { "privacy".into() } else { say(e) })?;
        catch(&c, EASY, 1, stop, ready, &mut *f)
    }, Some(gone))
}
pub fn play(id: &str, mut f: Play, gone: Gone) -> Result<Running, String> {
    let id = id.to_string();
    on_thread("sound-ear", Default::default(), move |stop, ready| unsafe {
        let c: IAudioClient = device(&id, false).and_then(|d| d.Activate(CLSCTX_ALL, None)).map_err(say)?;
        // Said outright as well, since talk and alarms are the kinds that push music aside.
        if let Ok(c) = c.cast::<IAudioClient2>() { let _ = c.SetClientProperties(&AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: AudioCategory_Other, ..Default::default() }); }
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, EASY, 300_000, 0, &form(2), None).map_err(say)?;
        let e = Event(CreateEventW(None, false, false, None).map_err(say)?);
        c.SetEventHandle(e.0).map_err(say)?;
        let room = c.GetBufferSize().map_err(say)?;
        let r: IAudioRenderClient = c.GetService().map_err(say)?;
        c.Start().map_err(say)?;
        ready();
        let mut left: std::collections::VecDeque<f32> = Default::default();
        let mut step = [0f32; 960];
        while !stop.load(Relaxed) {
            if WaitForSingleObject(e.0, 200) != WAIT_OBJECT_0 { c.GetCurrentPadding().map_err(say)?; continue; }
            // Never more than 30 ms ahead: what is written waits to be heard.
            let n = room.min(1440).saturating_sub(c.GetCurrentPadding().map_err(say)?);
            if n == 0 { continue; }
            while left.len() < n as usize * 2 { f(&mut step); left.extend(&step); }
            let p = r.GetBuffer(n).map_err(say)? as *mut f32;
            for (i, x) in left.drain(..n as usize * 2).enumerate() { *p.add(i) = x; }
            r.ReleaseBuffer(n, 0).map_err(say)?;
        }
        let _ = c.Stop();
        Ok(())
    }, Some(gone))
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(HANDLE);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl { fn ActivateCompleted(&self, _: windows::core::Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> { unsafe { SetEvent(self.0) } } }

/// The first process of a program for talking; the others are its children.
fn talker() -> Option<u32> {
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut v: Vec<(u32, u32)> = vec![];
        let mut ok = Process32FirstW(h, &mut e).is_ok();
        while ok { let n = String::from_utf16_lossy(&e.szExeFile[..e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0)]); if talks(&n) { v.push((e.th32ProcessID, e.th32ParentProcessID)); } ok = Process32NextW(h, &mut e).is_ok(); }
        let _ = CloseHandle(h);
        v.iter().find(|(_, up)| !v.iter().any(|(id, _)| id == up)).map(|x| x.0)
    }
}
/// What other programs play. Programs for talking come and go, so somebody looks after them every other second.
pub fn overhear(who: Whose, f: Hear) -> Result<Running, String> {
    let f = Arc::new(Mutex::new(f));
    let start = move |pid: Option<u32>, with: bool| -> Result<Running, String> {
        let f1 = f.clone();
        let hear: Hear = Box::new(move |b| (f1.lock().unwrap())(b));
        match pid {
            Some(p) => tree(p, with, hear),
            None => { let f2 = f.clone(); tree(std::process::id(), false, hear).or_else(|_| whole(Box::new(move |b| (f2.lock().unwrap())(b)))) }
        }
    };
    match who {
        Whose::All => return start(None, false),
        Whose::Only(p) => return start(Some(p.pid), true),
        _ => {}
    }
    let with = who == Whose::Talk;
    let stop = Arc::new(AtomicBool::new(false));
    let end = End(stop.clone());
    let mut now = talker();
    let mut on = match (with, now) { (true, None) => None, (_, p) => match start(p, with) { Ok(r) => Some(r), Err(e) if !with => return start(None, false).map_err(|_| e), Err(e) => return Err(e) } };
    std::thread::spawn(move || {
        let mut n = 0;
        while !stop.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(100));
            n += 1;
            if n % 20 != 0 { continue; }
            let p = talker();
            if p != now { now = p; on = None; if !(with && p.is_none()) { on = start(p, with).ok(); } }
        }
        drop(on);
    });
    Ok(Running(Box::new(end)))
}
/// What the loudspeaker plays, whoever it comes from: all that an older Windows can do.
fn whole(mut f: Hear) -> Result<Running, String> {
    on_thread("sound-all", Default::default(), move |stop, ready| unsafe {
        let c: IAudioClient = device("", false).map_err(say)?.Activate(CLSCTX_ALL, None).map_err(say)?;
        catch(&c, AUDCLNT_STREAMFLAGS_LOOPBACK | EASY, 2, stop, ready, &mut *f)
    }, None)
}
/// Everything the computer plays except one program and its children, or only those. Windows can do that since the version of 2020.
fn tree(pid: u32, with: bool, mut f: Hear) -> Result<Running, String> {
    on_thread("sound-tv", Default::default(), move |stop, ready| unsafe {
        let mut how = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: if with { PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE } else { PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE } } },
        };
        let mut v = std::mem::ManuallyDrop::new(PROPVARIANT::default());
        (*v.Anonymous.Anonymous).vt = VT_BLOB;
        (*v.Anonymous.Anonymous).Anonymous.blob = BLOB { cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: &mut how as *mut _ as *mut u8 };
        let e = Event(CreateEventW(None, false, false, None).map_err(say)?);
        let h: IActivateAudioInterfaceCompletionHandler = Done(e.0).into();
        let op = ActivateAudioInterfaceAsync(PCWSTR(w!("VAD\\Process_Loopback").0), &IAudioClient::IID, Some(&*v), &h).map_err(say)?;
        if WaitForSingleObject(e.0, 3000) != WAIT_OBJECT_0 { return Err("the system did not answer".into()); }
        let (mut r, mut c) = (windows::core::HRESULT(0), None);
        op.GetActivateResult(&mut r, &mut c).map_err(say)?;
        r.ok().map_err(say)?;
        let c: IAudioClient = c.ok_or("nothing to listen to")?.cast().map_err(say)?;
        catch(&c, AUDCLNT_STREAMFLAGS_LOOPBACK | EASY, 2, stop, ready, &mut *f)
    }, None)
}
