//! Pictures from an X11 desktop, through memory that both sides see.
use crate::{cpu::{Arrow, Mill, Pixels}, *};
use std::{os::fd::AsRawFd, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::Duration};
use x11rb::{connection::{Connection, RequestConnection}, protocol::{randr::ConnectionExt as _, shm::ConnectionExt as _, xfixes::ConnectionExt as _, xproto::{Atom, AtomEnum, ConnectionExt as _, ImageFormat, Window}}, rust_connection::RustConnection};

fn say(e: impl std::fmt::Display) -> String { e.to_string() }
fn text(c: &RustConnection, w: Window, a: Atom) -> Option<String> { let r = c.get_property(false, w, a, AtomEnum::ANY, 0, 200).ok()?.reply().ok()?; let s = String::from_utf8_lossy(&r.value).trim_end_matches('\0').to_string(); (!s.is_empty()).then_some(s) }
fn atom(c: &RustConnection, n: &str) -> Result<Atom, String> { Ok(c.intern_atom(false, n.as_bytes()).map_err(say)?.reply().map_err(say)?.atom) }
/// The screens, then the windows, newest first.
pub fn places() -> Result<Vec<Place>, String> {
    let (c, n) = x11rb::connect(None).map_err(say)?;
    let root = c.setup().roots[n].root;
    let mut v = vec![];
    if let Ok(m) = c.randr_get_monitors(root, true).map_err(say)?.reply() {
        for (i, m) in m.monitors.iter().enumerate() { let name = c.get_atom_name(m.name).ok().and_then(|r| r.reply().ok()).map(|r| String::from_utf8_lossy(&r.name).to_string()).unwrap_or_default(); v.push(Place { source: Source::Screen(i as u64), name, w: m.width as u32, h: m.height as u32 }); }
    }
    if v.is_empty() { let s = &c.setup().roots[n]; v.push(Place { source: Source::Screen(0), name: String::new(), w: s.width_in_pixels as u32, h: s.height_in_pixels as u32 }); }
    let (list, name, old, pid) = (atom(&c, "_NET_CLIENT_LIST_STACKING")?, atom(&c, "_NET_WM_NAME")?, AtomEnum::WM_NAME.into(), atom(&c, "_NET_WM_PID")?);
    if let Ok(r) = c.get_property(false, root, list, AtomEnum::WINDOW, 0, 1000).map_err(say)?.reply() {
        for w in r.value32().into_iter().flatten().collect::<Vec<_>>().into_iter().rev() {
            if c.get_property(false, w, pid, AtomEnum::CARDINAL, 0, 1).ok().and_then(|r| r.reply().ok()).and_then(|r| r.value32()?.next()) == Some(std::process::id()) { continue; }
            let Some(t) = text(&c, w, name).or_else(|| text(&c, w, old)) else { continue };
            let Ok(g) = c.get_geometry(w).map_err(say)?.reply() else { continue };
            if g.width < 64 || g.height < 64 { continue; }
            v.push(Place { source: Source::Window(w as u64), name: t, w: g.width as u32, h: g.height as u32 });
        }
    }
    Ok(v)
}
struct Shm { seg: u32, p: *mut u8, len: usize }
unsafe impl Send for Shm {}
impl Drop for Shm { fn drop(&mut self) { unsafe { libc::munmap(self.p.cast(), self.len); } } }
fn shm(c: &RustConnection, len: usize) -> Result<Shm, String> {
    let seg = c.generate_id().map_err(say)?;
    let r = c.shm_create_segment(seg, len as u32, false).map_err(say)?.reply().map_err(say)?;
    let p = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, r.shm_fd.as_raw_fd(), 0) };
    if p == libc::MAP_FAILED { return Err("no shared memory".into()); }
    Ok(Shm { seg, p: p.cast(), len })
}
pub fn start(window: bool, id: u64, p: Plan, sink: Arc<dyn Sink>) -> Result<Running, String> {
    let (c, n) = x11rb::connect(None).map_err(|e| format!("There is no X11 desktop here: {e}"))?;
    let s = &c.setup().roots[n];
    let (root, sw, sh) = (s.root, s.width_in_pixels as u32, s.height_in_pixels as u32);
    if c.extension_information("MIT-SHM").map_err(say)?.is_none() { return Err("This desktop doesn't share its pictures".into()); }
    c.shm_query_version().map_err(say)?.reply().map_err(say)?;
    let fixes = c.xfixes_query_version(5, 0).map_err(say)?.reply().is_ok();
    // Where it lies on the whole desk: left, top, width, height.
    let lies = move |c: &RustConnection| -> Option<[i32; 4]> {
        let r = if window { let g = c.get_geometry(id as u32).ok()?.reply().ok()?; let t = c.translate_coordinates(id as u32, root, 0, 0).ok()?.reply().ok()?; [t.dst_x as i32, t.dst_y as i32, g.width as i32, g.height as i32] }
        else { match c.randr_get_monitors(root, true).ok()?.reply().ok().and_then(|m| m.monitors.get(id as usize).cloned()) { Some(m) => [m.x as i32, m.y as i32, m.width as i32, m.height as i32], None => [0, 0, sw as i32, sh as i32] } };
        let (x, y) = (r[0].clamp(0, sw as i32 - 16), r[1].clamp(0, sh as i32 - 16));
        Some([x, y, (r[0] + r[2] - x).clamp(16, sw as i32 - x), (r[1] + r[3] - y).clamp(16, sh as i32 - y)])
    };
    let at = lies(&c).ok_or("That window is gone")?;
    let [_, _, cw, ch] = Mill::part(p.crop, at[2] as usize, at[3] as usize);
    let (w, h) = fit(cw as u32, ch as u32, p.high);
    let mem = shm(&c, (sw * sh * 4) as usize)?;
    struct End(Arc<AtomicBool>);
    impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); } }
    let stop = Arc::new(AtomicBool::new(false));
    let end = End(stop.clone());
    sink.ready(Ready { w, h, pool: None, way: "X11, through memory".into() });
    std::thread::Builder::new().name("screen".into()).spawn(move || {
        let mem = mem;
        let mut mill = Mill::new(w, h, p.crop);
        let mut at = at;
        let mut arrow = Arrow::default();
        let mut shape = 0;
        let begun = Instant::now();
        let mut n = 0u64;
        while !stop.load(Relaxed) {
            if window && n % 10 == 0 { match lies(&c) { Some(a) => at = a, None => { sink.gone("The window was closed".into()); return; } } }
            let ok = c.shm_get_image(root, at[0] as i16, at[1] as i16, at[2] as u16, at[3] as u16, !0, ImageFormat::Z_PIXMAP.into(), mem.seg, 0).ok().and_then(|r| r.reply().ok()).is_some();
            let mut spot = None;
            if fixes && let Some(q) = c.query_pointer(root).ok().and_then(|r| r.reply().ok()) {
                let (x, y) = (q.root_x as i32 - at[0], q.root_y as i32 - at[1]);
                if x >= 0 && y >= 0 && x < at[2] && y < at[3] {
                    let [px, py, pw, ph] = Mill::part(p.crop, at[2] as usize, at[3] as usize);
                    spot = Some((((x - px as i32) as f32 / pw as f32).clamp(0.0, 1.0), ((y - py as i32) as f32 / ph as f32).clamp(0.0, 1.0)));
                    // The picture of the pointer is only fetched now and then: it seldom changes.
                    if p.pointer && (n % 6 == 0 || shape == 0) && let Some(i) = c.xfixes_get_cursor_image().ok().and_then(|r| r.reply().ok()) && i.cursor_serial != shape {
                        shape = i.cursor_serial;
                        arrow = Arrow { rgba: i.cursor_image.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, (c >> 24) as u8]).collect(), w: i.width as usize, h: i.height as usize, hot: (i.xhot as i32, i.yhot as i32), ..Default::default() };
                    }
                    (arrow.x, arrow.y, arrow.on) = (x - arrow.hot.0, y - arrow.hot.1, p.pointer);
                } else { arrow.on = false; }
            }
            if ok {
                let len = (at[2] * at[3] * 4) as usize;
                let data = unsafe { std::slice::from_raw_parts(mem.p, len) };
                match mill.turn(Pixels { data, stride: at[2] as usize * 4, w: at[2] as usize, h: at[3] as usize, red: false }, Some(&arrow)) { Ok(r) => sink.shot(Shot { raw: Arc::new(r), at: Instant::now(), pointer: spot }), Err(e) => crate::run::log(&e) }
            }
            n += 1;
            let due = begun + Duration::from_secs_f64(n as f64 / p.fps as f64);
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() && due.elapsed().as_millis() > 200 { n = (begun.elapsed().as_secs_f64() * p.fps as f64) as u64; } else { std::thread::sleep(left); }
        }
    }).map_err(say)?;
    Ok(Running(Box::new(end)))
}
/// Takes these keys (Linux codes) together with Super for ourselves, whoever has the keyboard. Tells which one was pressed.
pub fn hot(codes: &[u8], tell: impl Fn(usize) + Send + 'static) -> Option<Running> {
    use x11rb::protocol::{Event, xproto::{GrabMode, ModMask}};
    let (c, n) = x11rb::connect(None).ok()?;
    let root = c.setup().roots[n].root;
    let codes: Vec<u8> = codes.iter().map(|k| k + 8).collect();
    for k in &codes { for lock in [ModMask::default(), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2] { c.grab_key(false, root, ModMask::M4 | lock, *k, GrabMode::ASYNC, GrabMode::ASYNC).ok()?.check().ok()?; } }
    struct End(Arc<AtomicBool>);
    impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); } }
    let stop = Arc::new(AtomicBool::new(false));
    let end = End(stop.clone());
    std::thread::Builder::new().name("shortcuts".into()).spawn(move || while !stop.load(Relaxed) {
        match c.poll_for_event() { Ok(Some(Event::KeyPress(e))) => if let Some(i) = codes.iter().position(|k| *k == e.detail) { tell(i); }, Ok(Some(_)) => {}, Ok(None) => std::thread::sleep(Duration::from_millis(15)), Err(_) => return }
    }).ok()?;
    Some(Running(Box::new(end)))
}
/// The screen that the pointer is on, and where it begins.
pub fn still() -> Result<(crate::still::Image, i32, i32), String> {
    let (c, n) = x11rb::connect(None).map_err(|e| format!("There is no X11 desktop here: {e}"))?;
    let s = &c.setup().roots[n];
    let q = c.query_pointer(s.root).map_err(say)?.reply().map_err(say)?;
    let (px, py) = (q.root_x as i32, q.root_y as i32);
    let m = c.randr_get_monitors(s.root, true).map_err(say)?.reply().map(|r| r.monitors).unwrap_or_default();
    let on = |m: &&x11rb::protocol::randr::MonitorInfo| px >= m.x as i32 && py >= m.y as i32 && px < m.x as i32 + m.width as i32 && py < m.y as i32 + m.height as i32;
    let (x, y, w, h) = m.iter().find(on).or(m.first()).map_or((0, 0, s.width_in_pixels, s.height_in_pixels), |m| (m.x, m.y, m.width, m.height));
    let r = c.get_image(ImageFormat::Z_PIXMAP, s.root, x, y, w, h, !0).map_err(say)?.reply().map_err(say)?;
    if r.data.len() != w as usize * h as usize * 4 { return Err("This screen counts its colours in a way that can't be read".into()); }
    Ok((crate::still::from_blue(w as usize, h as usize, r.data), x as i32, y as i32))
}
/// Owns the clipboard with this picture until something else is copied.
pub fn hold(png: Vec<u8>, ready: impl FnOnce()) -> Result<(), String> {
    if std::env::var_os("DISPLAY").is_none() { return Err("This desktop doesn't take pictures on its clipboard. Save it instead.".into()); }
    use x11rb::{protocol::{Event, xproto::{ChangeWindowAttributesAux, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, WindowClass}}, wrapper::ConnectionExt as _};
    let (c, n) = x11rb::connect(None).map_err(say)?;
    let (root, visual) = (c.setup().roots[n].root, c.setup().roots[n].root_visual);
    let w = c.generate_id().map_err(say)?;
    c.create_window(0, w, root, -10, -10, 1, 1, 0, WindowClass::INPUT_OUTPUT, visual, &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE)).map_err(say)?;
    let (clip, targets, image, incr, stamp, multi) = (atom(&c, "CLIPBOARD")?, atom(&c, "TARGETS")?, atom(&c, "image/png")?, atom(&c, "INCR")?, atom(&c, "TIMESTAMP")?, atom(&c, "MULTIPLE")?);
    // The server's own time, as the rules want it.
    c.change_property8(PropMode::APPEND, w, stamp, AtomEnum::STRING, b"").map_err(say)?;
    c.flush().map_err(say)?;
    let time = loop { if let Event::PropertyNotify(e) = c.wait_for_event().map_err(say)? { break e.time; } };
    c.set_selection_owner(w, clip, time).map_err(say)?;
    if c.get_selection_owner(clip).map_err(say)?.reply().map_err(say)?.owner != w { return Err("The clipboard is busy".into()); }
    ready();
    const STEP: usize = 200_000;
    // Large pictures go over in pieces: whom, under which name, how far.
    let mut going: Vec<(Window, Atom, usize)> = vec![];
    loop {
        match c.wait_for_event().map_err(say)? {
            Event::SelectionClear(e) if e.selection == clip => { if going.is_empty() { return Ok(()); } }
            Event::SelectionRequest(e) => {
                let prop = if e.property == x11rb::NONE { e.target } else { e.property };
                let mut give = |target: Atom, prop: Atom| -> Result<bool, String> {
                    if target == targets { c.change_property32(PropMode::REPLACE, e.requestor, prop, AtomEnum::ATOM, &[targets, stamp, multi, image]).map_err(say)?; return Ok(true); }
                    if target == stamp { c.change_property32(PropMode::REPLACE, e.requestor, prop, AtomEnum::INTEGER, &[time]).map_err(say)?; return Ok(true); }
                    if target != image { return Ok(false); }
                    if png.len() <= STEP { c.change_property8(PropMode::REPLACE, e.requestor, prop, image, &png).map_err(say)?; return Ok(true); }
                    c.change_window_attributes(e.requestor, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY)).map_err(say)?;
                    c.change_property32(PropMode::REPLACE, e.requestor, prop, incr, &[png.len() as u32]).map_err(say)?;
                    going.retain(|g| (g.0, g.1) != (e.requestor, prop));
                    going.push((e.requestor, prop, 0));
                    Ok(true)
                };
                let good = if e.target == multi {
                    let r = c.get_property(false, e.requestor, prop, AtomEnum::ANY, 0, 64).map_err(say)?.reply().map_err(say)?;
                    let v: Vec<u32> = r.value32().into_iter().flatten().collect();
                    for p in v.chunks_exact(2) { give(p[0], p[1])?; }
                    true
                } else { give(e.target, prop)? };
                let _ = c.send_event(false, e.requestor, EventMask::NO_EVENT, SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: e.time, requestor: e.requestor, selection: e.selection, target: e.target, property: if good { prop } else { x11rb::NONE } });
                c.flush().map_err(say)?;
            }
            Event::PropertyNotify(e) if e.state == x11rb::protocol::xproto::Property::DELETE => {
                if let Some(i) = going.iter().position(|g| (g.0, g.1) == (e.window, e.atom)) {
                    let (who, prop, at) = going[i];
                    let end = (at + STEP).min(png.len());
                    c.change_property8(PropMode::REPLACE, who, prop, image, &png[at..end]).map_err(say)?;
                    if at == end { going.remove(i); } else { going[i].2 = end; }
                    c.flush().map_err(say)?;
                    if going.is_empty() && c.get_selection_owner(clip).map_err(say)?.reply().map_err(say)?.owner != w { return Ok(()); }
                }
            }
            Event::DestroyNotify(e) => { going.retain(|g| g.0 != e.window); }
            _ => {}
        }
    }
}
