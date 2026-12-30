//! A window: brings mouse and keys in and pictures out. Draws only when something changed. The editor and the
//! recorder both live in one of these.
use crate::{brand, ui::theme};
use egui::{Pos2, Rect, pos2, vec2};
use outtake_render::{Gpu, gpu};
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc, time::{Duration, Instant}};
use winit::{
    application::ApplicationHandler,
    cursor::{Cursor, CursorIcon},
    data_transfer::{DataTransferId, DataTransferSendBuilder, TypeHint},
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ButtonSource, ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, PointerKind, TabletToolButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, DndAction, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    raw_window_handle as rwh,
    window::{ImeCapabilities, ImeEnableRequest, ImeRequest, ImeRequestData, ResizeDirection, Window, WindowAttributes, WindowId, WindowLevel},
};

pub type Wake = Arc<dyn Fn() + Send + Sync>;
/// What a window's content gets to work with.
#[derive(Clone)]
pub struct Stage { pub gpu: Arc<Gpu>, pub paint: Rc<RefCell<egui_wgpu::Renderer>>, pub wake: Wake }
impl Stage {
    /// Makes a texture known to the interface.
    pub fn show(&self, t: &wgpu::Texture) -> egui::TextureId { self.paint.borrow_mut().register_native_texture(&self.gpu.device, &t.create_view(&Default::default()), wgpu::FilterMode::Linear) }
    pub fn drop(&self, id: egui::TextureId) { self.paint.borrow_mut().free_texture(&id) }
}
/// What the window should do, and what it looks like now.
#[derive(Default)]
pub struct Win { pub maximized: bool, pub full: bool, pub focused: bool, pub dropping: Option<Pos2>, pub min: bool, pub max: bool, pub close: bool, pub drag: bool, pub full_toggle: bool, pub size: Option<egui::Vec2>, pub front: bool, pub modal_focus: bool }
pub trait Face {
    fn show(&mut self, ui: &mut egui::Ui, win: &mut Win);
    /// What has to go on while nobody can see the window: a desktop doesn't ask a hidden window for pictures.
    fn think(&mut self, _win: &mut Win) {}
    /// Before the window goes to sleep. Says when to look again.
    fn tick(&mut self) -> Option<Duration> { None }
    fn dropped(&mut self, _files: Vec<PathBuf>, _at: Option<Pos2>) {}
    /// Somebody wants to close it. True when it may.
    fn close(&mut self) -> bool { true }
    fn done(&self) -> bool { false }
    /// The graphics are gone: keep what must not be lost, before the program starts anew.
    fn rescue(&mut self) {}
    /// The last thing that happens.
    fn bye(&mut self, _size: egui::Vec2, _maximized: bool) {}
    fn zoom(&self) -> f32 { 1.0 }
}
#[derive(Clone)]
pub struct Look { pub title: String, pub size: [f32; 2], pub min: [f32; 2], pub fixed: bool, pub top: bool, pub maximized: bool, /// Covers a whole screen: the one that begins here, or the one the desktop likes.
    pub cover: Option<Option<(i32, i32)>> }

type Make = Box<dyn FnOnce(Stage) -> Box<dyn Face>>;
pub fn run(look: Look, make: impl FnOnce(Stage) -> Box<dyn Face> + 'static) -> Result<(), String> {
    let l = EventLoop::new().map_err(|e| e.to_string())?;
    l.run_app(Box::new(Boot { app: None, make: Some(Box::new(make)), look, start: Instant::now(), woken: true, due: None, spins: 0, begun: Instant::now() })).map_err(|e| e.to_string())
}
struct Boot { app: Option<App>, make: Option<Make>, look: Look, start: Instant, woken: bool, due: Option<Instant>, /// Rounds in which nothing happened, since when.
    spins: u32, begun: Instant }
struct App {
    win: Arc<dyn Window>, surface: wgpu::Surface<'static>, conf: wgpu::SurfaceConfiguration, gpu: Arc<Gpu>, face: Box<dyn Face>,
    ctx: egui::Context, paint: Rc<RefCell<egui_wgpu::Renderer>>, jobs: Vec<egui::ClippedPrimitive>, screen: egui_wgpu::ScreenDescriptor, input: egui::RawInput, bar: Win, start: Instant,
    mods: ModifiersState, at: Pos2, fresh: bool, again: Option<Instant>, pressed: Vec<egui::PointerButton>, cursor: Option<CursorIcon>, ime: bool,
    drag: Option<(DataTransferId, Pos2, bool)>, paste: bool, shown: bool, round: bool, fixed: bool, corners: Option<Corners>, stats: Option<Stats>, quit: bool, inst: wgpu::Instance, look: Look, paced: bool,
}
/// Measuring for the tests: OUTTAKE_STATS=file.
struct Stats { file: PathBuf, first: Option<Duration>, frames: u32, work: Vec<f32> }

impl ApplicationHandler for Boot {
    fn can_create_surfaces(&mut self, el: &dyn ActiveEventLoop) {
        if self.app.is_some() { return; }
        match App::new(el, self.start, &self.look, self.make.take().unwrap()) { Ok(a) => self.app = Some(a), Err(e) => { outtake_core::diary::line(&format!("no graphics: {e}")); eprintln!("{}: {e}", brand::NAME); complain(&e); el.exit(); } }
    }
    fn proxy_wake_up(&mut self, _: &dyn ActiveEventLoop) { self.woken = true; self.spins = 0; if let Some(a) = &mut self.app { a.touch(); } }
    fn window_event(&mut self, el: &dyn ActiveEventLoop, id: WindowId, e: WindowEvent) { self.spins = 0; if let Some(a) = &mut self.app && a.win.id() == id { a.event(el, e); } }
    fn about_to_wait(&mut self, el: &dyn ActiveEventLoop) {
        let Some(a) = &mut self.app else { return };
        let now = Instant::now();
        // A system that keeps waking us for nothing (Wine does, now and then) must not cost a whole processor.
        if self.spins == 0 { self.begun = now; }
        self.spins += 1;
        if self.spins > 40 && now - self.begun < Duration::from_millis(5) * self.spins { std::thread::sleep(Duration::from_millis(8)); }
        if self.due.is_some_and(|t| t <= now) { self.woken = true; }
        if std::mem::take(&mut self.woken) { self.due = a.face.tick().map(|d| now + d); a.bar.focused = a.win.has_focus(); let mut b = std::mem::take(&mut a.bar); a.face.think(&mut b); a.bar = Win { maximized: b.maximized, full: b.full, ..Win::default() }; a.obey(b, Some(el)); }
        if a.quit || a.face.done() { a.leave(); el.exit(); return; }
        if a.again.is_some_and(|t| t <= now) { a.again = None; a.touch(); }
        let t = [self.due, a.again].into_iter().flatten().min();
        el.set_control_flow(t.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
/// Without a window there is no other place to say what is wrong.
pub fn complain(e: &str) {
    #[cfg(target_os = "linux")]
    { let _ = std::process::Command::new("zenity").args(["--error", "--title", brand::NAME, "--text"]).arg(format!("{} could not start its graphics: {e}\n\nIt needs a graphics driver with Vulkan.", brand::NAME)).spawn(); }
    #[cfg(windows)]
    unsafe {
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(std::ptr::null_mut(), w(&format!("{} could not start its graphics: {e}\n\nUpdating the graphics driver usually helps.", brand::NAME)).as_ptr(), w(brand::NAME).as_ptr(), 0x10);
    }
}

fn window(el: &dyn ActiveEventLoop, look: &Look) -> Result<Arc<dyn Window>, String> {
        let (mut size,mut minimum)=(look.size,look.min);
        // Restored/default dimensions can come from a larger or lower-DPI display.
        // Keep every title-bar control and timeline button within the active screen.
        if !look.fixed && !look.maximized && look.cover.is_none() {
            if let Some(m)=el.primary_monitor().or_else(||el.available_monitors().next()) && let Some(mode)=m.current_video_mode() {
                let scale=m.scale_factor().max(1.0);let d=mode.size();
                let available=[(d.width as f64/scale-16.0).max(320.0) as f32,(d.height as f64/scale-48.0).max(240.0) as f32];
                for i in 0..2 {minimum[i]=minimum[i].min(available[i]);size[i]=size[i].clamp(minimum[i],available[i]);}
            }
        }
        let mut a = WindowAttributes::default().with_title(look.title.clone()).with_surface_size(LogicalSize::new(size[0], size[1])).with_min_surface_size(LogicalSize::new(minimum[0], minimum[1])).with_decorations(false).with_transparent(cfg!(not(windows))).with_resizable(!look.fixed).with_maximized(look.maximized);
        if let Some(at) = look.cover { let m = at.and_then(|at| el.available_monitors().find(|m| m.position().is_some_and(|p| (p.x, p.y) == at))); a = a.with_fullscreen(Some(winit::monitor::Fullscreen::Borderless(m))); }
        if look.top { a = a.with_window_level(WindowLevel::AlwaysOnTop); }
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::ActiveEventLoopExtWayland;
            a = if el.is_wayland() { a.with_platform_attributes(Box::new(winit::platform::wayland::WindowAttributesWayland::default().with_name(brand::ID, ""))) } else { a.with_platform_attributes(Box::new(winit::platform::x11::WindowAttributesX11::default().with_name(brand::ID, brand::ID))) };
        }
        #[cfg(windows)]
        { use winit::platform::windows::{CornerPreference, WindowAttributesWindows}; a = a.with_platform_attributes(Box::new(WindowAttributesWindows::default().with_undecorated_shadow(std::env::var_os("OUTTAKE_FLAT").is_none()).with_corner_preference(CornerPreference::Round))); }
        a = a.with_window_icon(icon());
        Ok(el.create_window(a).map_err(|e| e.to_string())?.into())
}
impl App {
    fn new(el: &dyn ActiveEventLoop, start: Instant, look: &Look, make: Make) -> Result<Self, String> {
        let win = window(el, look)?;
        // Vulkan first on Windows too: it is the way that is tried most, and it gets its shaders ready much faster than Direct3D.
        let open = |backends, soft| -> Result<(wgpu::Instance, wgpu::Surface<'static>, wgpu::Adapter), String> {
            let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
            d.backends = backends;
            d.flags = if std::env::var_os("OUTTAKE_VALIDATE").is_some() { wgpu::InstanceFlags::VALIDATION } else { wgpu::InstanceFlags::empty() };
            let inst = wgpu::Instance::new(d);
            let surface = inst.create_surface(Handle(win.clone(), el.owned_display_handle())).map_err(|e| e.to_string())?;
            let ad = wait(inst.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, force_fallback_adapter: soft, compatible_surface: Some(&surface), ..Default::default() })).map_err(|e| e.to_string())?;
            Ok((inst, surface, ad))
        };
        let ways: &[(wgpu::Backends, bool)] = if cfg!(windows) { &[(wgpu::Backends::VULKAN, false), (wgpu::Backends::DX12, false), (wgpu::Backends::DX12, true)] } else { &[(wgpu::Backends::VULKAN, false), (wgpu::Backends::VULKAN, true)] };
        let mut got = Err("no graphics".to_string());
        for (b, soft) in ways { got = open(*b, *soft); if got.is_ok() { break; } }
        let (inst, surface, ad) = got?;
        let (device, queue) = wait(ad.request_device(&gpu::describe(&ad))).map_err(|e| e.to_string())?;
        let gpu = Gpu::on(device, queue, &ad.get_info());
        let cap = surface.get_capabilities(&ad);
        use wgpu::{CompositeAlphaMode as A, PresentMode as P, TextureFormat as F};
        let format = [F::Bgra8Unorm, F::Rgba8Unorm].into_iter().find(|f| cap.formats.contains(f)).or(cap.formats.first().copied()).ok_or("this screen can't be drawn to")?;
        let s = win.surface_size();
        #[cfg(target_os = "linux")]
        let paced = { use winit::platform::wayland::ActiveEventLoopExtWayland; el.is_wayland() };
        #[cfg(not(target_os = "linux"))]
        let paced = false;
        // Wayland says itself when a new picture is wanted.
        let mode = if paced && cap.present_modes.contains(&P::Mailbox) { P::Mailbox } else { P::Fifo };
        let round = cap.alpha_modes.contains(&A::PreMultiplied) && !cfg!(windows);
        let mut conf = surface.get_default_config(&ad, s.width.max(1), s.height.max(1)).ok_or("this screen can't be drawn to")?;
        conf.format = format; conf.present_mode = mode; conf.desired_maximum_frame_latency = 1; conf.view_formats = vec![];
        conf.alpha_mode = if round { A::PreMultiplied } else if cap.alpha_modes.contains(&A::Opaque) { A::Opaque } else { cap.alpha_modes[0] };
        surface.configure(&gpu.device, &conf);
        let ctx = egui::Context::default();
        theme::setup(&ctx);
        ctx.options_mut(|o| { o.zoom_with_keyboard = false; // A second pass is only run on request (e.g. first modal measurement), never painted as a blank frame.
            o.max_passes = std::num::NonZeroUsize::new(2).unwrap(); });
        let paint = Rc::new(RefCell::new(egui_wgpu::Renderer::new(&gpu.device, format, egui_wgpu::RendererOptions { dithering: false, ..Default::default() })));
        let proxy = el.create_proxy();
        let face = make(Stage { gpu: gpu.clone(), paint: paint.clone(), wake: Arc::new(move || proxy.wake_up()) });
        let corners = round.then(|| Corners::new(&gpu.device, format));
        let mut a = Self {
            surface, conf, face, ctx, paint, jobs: vec![], screen: egui_wgpu::ScreenDescriptor { size_in_pixels: [1, 1], pixels_per_point: 1.0 }, input: egui::RawInput::default(), bar: Win::default(), start,
            mods: ModifiersState::empty(), at: Pos2::ZERO, fresh: true, again: None, pressed: vec![], cursor: Some(CursorIcon::Default), ime: false, drag: None, paste: false, shown: false, round, fixed: look.fixed, corners, quit: false, inst, look: look.clone(), paced,
            stats: std::env::var_os("OUTTAKE_STATS").map(|f| Stats { file: f.into(), first: None, frames: 0, work: vec![] }), gpu, win,
        };
        a.frame(None);
        a.win.request_redraw();
        Ok(a)
    }
    /// On Wayland no app can call its own hidden window back. A new one always comes to the front.
    fn anew(&mut self, el: &dyn ActiveEventLoop) {
        let (s, k) = (self.win.surface_size(), self.win.scale_factor());
        let l: LogicalSize<f32> = s.to_logical(k);
        let look = Look { size: [l.width, l.height], maximized: self.win.is_maximized(), ..self.look.clone() };
        let Ok(win) = window(el, &look) else { return };
        let Ok(surface) = self.inst.create_surface(Handle(win.clone(), el.owned_display_handle())) else { return };
        surface.configure(&self.gpu.device, &self.conf);
        self.surface = surface;
        self.win = win;
        (self.cursor, self.ime, self.pressed) = (Some(CursorIcon::Default), false, vec![]);
        self.input = egui::RawInput::default();
        self.frame(None);
        self.touch();
    }
    /// After the graphics card was reset (a driver that crashed, a laptop that slept): the same program again, with the work kept.
    fn reborn(&mut self) -> ! {
        self.face.rescue();
        outtake_core::diary::line("starting anew after the graphics went away");
        // Not in circles, when it happens at every start.
        if self.start.elapsed() > Duration::from_secs(15) && let Ok(me) = std::env::current_exe() { let _ = std::process::Command::new(me).args(std::env::args_os().skip(1).filter(|a| a.to_string_lossy().starts_with("--"))).spawn(); } else { complain("the graphics card stopped answering"); }
        outtake_core::diary::close();
        std::process::exit(1);
    }
    fn touch(&mut self) { self.fresh = true; self.win.request_redraw(); }
    fn ppp(&self) -> f32 { self.win.scale_factor() as f32 * self.face.zoom() }
    fn time(&self) -> f64 { self.start.elapsed().as_secs_f64() }
    fn leave(&mut self) {
        let s = self.win.surface_size();
        let k = self.win.scale_factor() as f32;
        self.face.bye(vec2(s.width as f32 / k, s.height as f32 / k), self.win.is_maximized() || self.win.fullscreen().is_some());
        if let Some(s) = &self.stats { let mut v = s.work.clone(); v.sort_by(f32::total_cmp); let q = |q: f32| v.get(((v.len().max(1) - 1) as f32 * q) as usize).copied().unwrap_or(0.0); let _ = std::fs::write(&s.file, format!("first picture {:.0} ms\nframes {}\nwork per frame: middle {:.2} ms, 95% {:.2} ms\n", s.first.unwrap_or_default().as_secs_f32() * 1000.0, s.frames, q(0.5), q(0.95))); }
    }

    fn frame(&mut self, el: Option<&dyn ActiveEventLoop>) {
        let t0 = Instant::now();
        let s = self.win.surface_size();
        if s.width == 0 || s.height == 0 { return; }
        if self.gpu.gone.load(std::sync::atomic::Ordering::Relaxed) { self.reborn(); }
        if s.width != self.conf.width || s.height != self.conf.height { (self.conf.width, self.conf.height) = (s.width, s.height); self.surface.configure(&self.gpu.device, &self.conf); self.fresh = true; }
        let ppp = self.ppp();
        if self.fresh || self.jobs.is_empty() { self.interface(el, ppp, [s.width, s.height]); }
        use wgpu::CurrentSurfaceTexture as T;
        let g = self.gpu.clone();
        let tex = match self.surface.get_current_texture() {
            T::Success(t) | T::Suboptimal(t) => t,
            T::Outdated | T::Lost | T::Validation => { self.surface.configure(&g.device, &self.conf); self.win.request_redraw(); return; }
            T::Timeout => { self.win.request_redraw(); return; }
            T::Occluded => return,
        };
        let to = tex.texture.create_view(&Default::default());
        let mut e = g.device.create_command_encoder(&Default::default());
        let mut paint = self.paint.borrow_mut();
        let more = paint.update_buffers(&g.device, &g.queue, &mut e, &self.jobs, &self.screen);
        {
            let c = theme::PANEL;
            let f = |v: u8| v as f64 / 255.0;
            let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: f(c.r()), g: f(c.g()), b: f(c.b()), a: 1.0 }), store: wgpu::StoreOp::Store } })], ..Default::default() }).forget_lifetime();
            paint.render(&mut p, &self.jobs, &self.screen);
            if self.round && !self.bar.maximized && !self.bar.full && let Some(c) = &self.corners { c.cut(&g, &mut p, 12.0 * ppp, [s.width, s.height]); }
        }
        drop(paint);
        g.queue.submit(more.into_iter().chain([e.finish()]));
        self.win.pre_present_notify();
        g.queue.present(tex);
        self.shown = true;
        if let Some(s) = &mut self.stats { s.frames += 1; if s.first.is_none() { s.first = Some(self.start.elapsed()); let _ = std::fs::write(&s.file, format!("first picture {:.0} ms\n", s.first.unwrap().as_secs_f32() * 1000.0)); } s.work.push(t0.elapsed().as_secs_f32() * 1000.0); }
    }
    fn interface(&mut self, el: Option<&dyn ActiveEventLoop>, ppp: f32, size: [u32; 2]) {
        self.fresh = false;
        self.bar.maximized = self.win.is_maximized();
        self.bar.full = self.win.fullscreen().is_some();
        self.bar.focused = self.win.has_focus();
        self.bar.dropping = self.drag.as_ref().filter(|d| d.2).map(|d| d.1);
        let mut raw = std::mem::take(&mut self.input);
        // One press or release to a picture: when pictures are slow, a quick hand lets go of one thing and
        // presses the next between two of them, and the first drag would then run on with the second.
        if let Some(n) = raw.events.iter().position(|e| matches!(e, egui::Event::PointerButton { .. })) && n + 1 < raw.events.len() {
            self.input.events = raw.events.split_off(n + 1);
            self.touch();
        }
        raw.time = Some(self.time());
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32 / ppp, size[1] as f32 / ppp)));
        raw.max_texture_side = Some(self.gpu.device.limits().max_texture_dimension_2d as usize);
        raw.focused = self.win.has_focus();
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(ppp);
        self.ctx.set_pixels_per_point(ppp);
        let had = self.ctx.memory(|m| m.focused());
        let (face, bar) = (&mut self.face, &mut self.bar);
        let mut out = self.ctx.run_ui(raw, |ui| face.show(ui, bar));
        let g = self.gpu.clone();
        {
            let mut paint = self.paint.borrow_mut();
            for (id, d) in &out.textures_delta.set { for d in d { paint.update_texture(&g.device, &g.queue, *id, d); } }
            self.jobs = self.ctx.tessellate(out.shapes, out.pixels_per_point);
            for id in &out.textures_delta.free { paint.free_texture(id); }
            // The renderer has applied every delta. egui checks that the
            // consumer acknowledges them, including in debug builds.
            out.textures_delta.clear();
        }
        self.screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point: ppp };
        if let Some(v) = out.viewport_output.get(&egui::ViewportId::ROOT) {
            if v.repaint_delay.is_zero() { self.fresh = true; self.win.request_redraw(); self.again = None; }
            else { self.again = Instant::now().checked_add(v.repaint_delay).filter(|_| v.repaint_delay < Duration::from_secs(3600)); }
        }
        let c = icon_of(out.platform_output.cursor_icon);
        if c != self.cursor && self.edge().is_none() { self.win.set_cursor_visible(c.is_some()); if let Some(i) = c { self.win.set_cursor(Cursor::Icon(i)); } self.cursor = c; }
        for c in out.platform_output.commands { if let egui::OutputCommand::CopyText(t) = c && let Some(el) = el { let _ = el.set_clipboard(DataTransferSendBuilder::new(t).with_type(TypeHint::Plaintext, |t: &String, _| Some(t.clone())).build()); } }
        let typing = out.platform_output.ime.map(|i| i.cursor_rect);
        // In the editor only text fields keep focus, so space always plays.
        // Inside a modal, preserve button/menu focus for arrows, Tab, Enter and Escape.
        // One that was only just given focus shows its cursor from the next picture on.
        if typing.is_none() && !self.bar.modal_focus && !egui::Popup::is_any_open(&self.ctx) && let Some(f) = self.ctx.memory(|m| m.focused()) { if had == Some(f) { self.ctx.memory_mut(|m| m.surrender_focus(f)); } else { self.fresh = true; self.win.request_redraw(); } }
        self.typing(typing, ppp);
        let b = std::mem::take(&mut self.bar);
        self.bar = Win { maximized: b.maximized, full: b.full, ..Win::default() };
        self.obey(b, el);
    }
    fn obey(&mut self, b: Win, el: Option<&dyn ActiveEventLoop>) {
        if b.drag { self.input.events.push(egui::Event::PointerButton { pos: self.at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }); self.pressed.clear(); let _ = self.win.drag_window(); }
        if b.min { self.win.set_minimized(true); }
        if b.front { if self.paced && !self.win.has_focus() && let Some(el) = el { self.anew(el); } else { self.win.set_minimized(false); self.win.focus_window(); } }
        if b.max && !self.fixed { self.win.set_maximized(!self.win.is_maximized()); }
        if b.close && self.face.close() { self.quit = true; }
        if b.full_toggle { self.full_screen(); }
        if let Some(s) = b.size { let k = self.face.zoom(); let l = LogicalSize::new((s.x * k) as f64, (s.y * k) as f64); if self.fixed { self.win.set_min_surface_size(Some(l.into())); } let _ = self.win.request_surface_size(l.into()); self.touch(); }
    }
    /// Turns the input method on only while a text field has the focus, so that it never swallows a shortcut.
    fn typing(&mut self, r: Option<Rect>, ppp: f32) {
        let data = |r: Rect| ImeRequestData::default().with_cursor_area(PhysicalPosition::new(r.left() * ppp, r.top() * ppp).into(), PhysicalSize::new(1.0, r.height() * ppp).into());
        match (r, self.ime) {
            (Some(r), false) => { if let Some(q) = ImeEnableRequest::new(ImeCapabilities::new().with_cursor_area(), data(r)) { let _ = self.win.request_ime_update(ImeRequest::Enable(q)); } self.ime = true; }
            (Some(r), true) => { let _ = self.win.request_ime_update(ImeRequest::Update(data(r))); }
            (None, true) => { let _ = self.win.request_ime_update(ImeRequest::Disable); self.ime = false; }
            _ => {}
        }
    }
    fn full_screen(&mut self) { let on = self.win.fullscreen().is_some(); self.win.set_fullscreen((!on).then_some(winit::monitor::Fullscreen::Borderless(None))); self.touch(); }
    fn egui_mods(&self) -> egui::Modifiers { let m = self.mods; egui::Modifiers { alt: m.alt_key(), ctrl: m.control_key(), shift: m.shift_key(), mac_cmd: false, command: m.control_key() } }
    fn to(&self, p: PhysicalPosition<f64>) -> Pos2 { let k = self.ppp(); pos2(p.x as f32 / k, p.y as f32 / k) }

    fn event(&mut self, el: &dyn ActiveEventLoop, e: WindowEvent) {
        match e {
            WindowEvent::RedrawRequested => self.frame(Some(el)),
            WindowEvent::SurfaceResized(_) | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::ThemeChanged(_) => self.touch(),
            WindowEvent::CloseRequested => { if self.face.close() { self.quit = true; } self.touch(); }
            WindowEvent::Focused(on) => { if !on { for b in std::mem::take(&mut self.pressed) { self.input.events.push(egui::Event::PointerButton { pos: self.at, button: b, pressed: false, modifiers: Default::default() }); } self.mods = ModifiersState::empty(); self.input.events.push(egui::Event::PointerGone); } self.input.events.push(egui::Event::WindowFocused(on)); self.touch(); }
            WindowEvent::ModifiersChanged(m) => { self.mods = m.state(); let m = self.egui_mods(); self.input.events.push(egui::Event::ModifiersChanged(m)); self.touch(); }
            WindowEvent::PointerMoved { position, .. } => { self.at = self.to(position); self.input.events.push(egui::Event::PointerMoved(self.at)); self.hint(); self.touch(); }
            WindowEvent::PointerEntered { position, kind, .. } => { if !matches!(kind, PointerKind::Touch(_)) { self.at = self.to(position); self.cursor = None; self.touch(); } }
            WindowEvent::PointerLeft { .. } => { if self.pressed.is_empty() { self.input.events.push(egui::Event::PointerGone); } self.touch(); }
            WindowEvent::PointerButton { state, position, button, .. } => {
                let b = match button {
                    ButtonSource::Mouse(MouseButton::Left) | ButtonSource::Touch { .. } | ButtonSource::TabletTool { button: TabletToolButton::Contact, .. } => egui::PointerButton::Primary,
                    ButtonSource::Mouse(MouseButton::Middle) => egui::PointerButton::Middle,
                    ButtonSource::Mouse(MouseButton::Right) | ButtonSource::TabletTool { button: TabletToolButton::Barrel, .. } => egui::PointerButton::Secondary,
                    _ => return,
                };
                self.at = self.to(position);
                let down = state == ElementState::Pressed;
                if down { if b == egui::PointerButton::Primary && let Some(d) = self.edge() { let _ = self.win.drag_resize_window(d); return; } if !self.pressed.contains(&b) { self.pressed.push(b); } }
                else { let n = self.pressed.len(); self.pressed.retain(|x| *x != b); if n == self.pressed.len() { return; } }
                self.input.events.push(egui::Event::PointerMoved(self.at));
                self.input.events.push(egui::Event::PointerButton { pos: self.at, button: b, pressed: down, modifiers: self.egui_mods() });
                self.touch();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let k = self.ppp();
                let (unit, delta, source) = match delta { MouseScrollDelta::LineDelta(x, y) => (egui::MouseWheelUnit::Line, vec2(x, y), egui::MouseWheelSource::Wheel), MouseScrollDelta::PixelDelta(p) => (egui::MouseWheelUnit::Point, vec2(p.x as f32 / k, p.y as f32 / k), egui::MouseWheelSource::Trackpad), _ => return };
                self.input.events.push(egui::Event::MouseWheel { unit, delta, phase: egui::TouchPhase::Move, source, modifiers: self.egui_mods() });
                self.touch();
            }
            WindowEvent::PinchGesture { delta, .. } => { self.input.events.push(egui::Event::Zoom((delta as f32).exp())); self.touch(); }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => { if !(is_synthetic && event.state == ElementState::Pressed) { self.key(el, event); } self.touch(); }
            WindowEvent::Ime(i) => {
                let chars = |t: &str, a: usize| t.char_indices().take_while(|c| c.0 < a).count();
                self.input.events.push(match i { Ime::Preedit(t, r) => egui::Event::Ime(egui::ImeEvent::Preedit { active_range_chars: r.map(|(a, b)| chars(&t, a)..chars(&t, b)), text: t }), Ime::Commit(t) => egui::Event::Ime(egui::ImeEvent::Commit(t)), Ime::DeleteSurrounding { before_bytes, after_bytes } => egui::Event::Ime(egui::ImeEvent::DeleteSurrounding { before_chars: before_bytes, after_chars: after_bytes }), _ => return });
                self.touch();
            }
            WindowEvent::DragEntered { id, position } => { let p = position.map_or(self.at, |p| self.to(p)); let good = el.data_transfer(id).is_ok_and(|d| d.has_type(&TypeHint::UriList)); let _ = el.set_valid_dnd_actions(id, if good { &[DndAction::Copy] } else { &[] }); self.drag = Some((id, p, good)); self.touch(); }
            WindowEvent::DragPosition { id, position, .. } => { let p = self.to(position); if let Some(d) = &mut self.drag { d.1 = p; } let _ = el.set_valid_dnd_actions(id, &[DndAction::Copy]); self.touch(); }
            WindowEvent::DragLeft { .. } => { self.drag = None; self.touch(); }
            WindowEvent::DragDropped { id, .. } => { let _ = el.fetch_data_transfer(id, &TypeHint::UriList); if let Some(d) = &mut self.drag { d.2 = false; } self.touch(); }
            WindowEvent::DataTransferReceived { value, .. } => {
                if let Some((_, at, _)) = self.drag.take() { if let Ok(u) = value.try_as_uris() { let f = u.iter().filter_map(|u| crate::desk::path_of(u)).collect(); self.face.dropped(f, Some(at)); } }
                else if std::mem::take(&mut self.paste) && let Ok(s) = value.try_as_string() { self.input.events.push(egui::Event::Paste(s)); }
                self.touch();
            }
            _ => {}
        }
    }
    /// Near the border the window can be made larger.
    fn edge(&self) -> Option<ResizeDirection> {
        if self.fixed || self.win.is_maximized() || self.win.fullscreen().is_some() || !self.pressed.is_empty() { return None; }
        let s = self.win.surface_size();
        let p = self.ppp();
        let (w, h, k) = (s.width as f32 / p, s.height as f32 / p, 5.0);
        let (l, r, t, b) = (self.at.x < k, self.at.x > w - k, self.at.y < k, self.at.y > h - k);
        use ResizeDirection as D;
        Some(match (l, r, t, b) { (true, _, true, _) => D::NorthWest, (_, true, true, _) => D::NorthEast, (true, _, _, true) => D::SouthWest, (_, true, _, true) => D::SouthEast, (true, ..) => D::West, (_, true, ..) => D::East, (_, _, true, _) => D::North, (_, _, _, true) => D::South, _ => return None })
    }
    fn hint(&mut self) {
        use ResizeDirection as D;
        let Some(d) = self.edge() else { return };
        let c = match d { D::North | D::South => CursorIcon::NsResize, D::East | D::West => CursorIcon::EwResize, D::NorthWest | D::SouthEast => CursorIcon::NwseResize, _ => CursorIcon::NeswResize };
        if self.cursor != Some(c) { self.win.set_cursor(Cursor::Icon(c)); self.cursor = Some(c); }
    }
    fn key(&mut self, el: &dyn ActiveEventLoop, e: KeyEvent) {
        let down = e.state == ElementState::Pressed;
        let ctrl = self.mods.control_key();
        if let Some(k) = egui_key(&e) { self.input.events.push(egui::Event::Key { key: k, physical_key: None, pressed: down, repeat: e.repeat, modifiers: self.egui_mods() }); }
        if !down { return; }
        if e.logical_key == Key::Named(NamedKey::F11) && !e.repeat { self.full_screen(); return; }
        if !self.ctx.egui_wants_keyboard_input() { return; }
        if ctrl { match e.key_without_modifiers.as_ref() { Key::Character("c") => self.input.events.push(egui::Event::Copy), Key::Character("x") => self.input.events.push(egui::Event::Cut), Key::Character("v") => { if let Ok(Some(id)) = el.clipboard() && el.fetch_data_transfer(id, &TypeHint::Plaintext).is_ok() { self.paste = true; } } _ => {} } }
        else if let Some(t) = &e.text { let s: String = t.chars().filter(|c| !c.is_control()).collect(); if !s.is_empty() { self.input.events.push(egui::Event::Text(s)); } }
    }
}
fn wait<F: Future>(f: F) -> F::Output { let mut f = std::pin::pin!(f); let w = std::task::Waker::noop(); let mut c = std::task::Context::from_waker(w); loop { if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut c) { return v; } std::thread::yield_now(); } }

/// Takes the corners off a window that brings its own frame.
struct Corners { pipe: wgpu::RenderPipeline, lay: wgpu::BindGroupLayout }
impl Corners {
    fn new(d: &wgpu::Device, format: wgpu::TextureFormat) -> Corners {
        let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl("
            @group(0) @binding(0) var<uniform> u: vec4f;
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0); }
            @fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f { let q = abs(p.xy - u.xy * 0.5) - u.xy * 0.5 + u.z; let d = length(max(q, vec2f(0.0))) - u.z; return vec4f(clamp(0.5 - d, 0.0, 1.0)); }".into()) });
        let lay = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }] });
        let l = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&lay)], immediate_size: 0 });
        let keep = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::SrcAlpha, operation: wgpu::BlendOperation::Add };
        let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: None, layout: Some(&l), vertex: wgpu::VertexState { module: &m, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() }, fragment: Some(wgpu::FragmentState { module: &m, entry_point: Some("fs"), targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState { color: keep, alpha: keep }), write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }), primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None });
        Corners { pipe, lay }
    }
    fn cut(&self, g: &Gpu, p: &mut wgpu::RenderPass<'static>, r: f32, size: [u32; 2]) {
        let b = g.uniform(&[size[0] as f32, size[1] as f32, r, 0.0f32]);
        let b = g.group(&self.lay, &[b.as_entire_binding()]);
        p.set_pipeline(&self.pipe);
        p.set_bind_group(0, &b, &[]);
        let k = (r.ceil() as u32 + 1).min(size[0]).min(size[1]);
        for (x, y) in [(0, 0), (size[0] - k, 0), (0, size[1] - k), (size[0] - k, size[1] - k)] { p.set_scissor_rect(x, y, k, k); p.draw(0..3, 0..1); }
    }
}
/// Window and display, held together for the surface.
struct Handle(Arc<dyn Window>, winit::event_loop::OwnedDisplayHandle);
impl rwh::HasWindowHandle for Handle { fn window_handle(&self) -> Result<rwh::WindowHandle<'_>, rwh::HandleError> { self.0.window_handle() } }
impl rwh::HasDisplayHandle for Handle { fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> { self.1.display_handle() } }
pub fn png(d: &[u8]) -> Option<(u32, u32, Vec<u8>)> { let mut p = png::Decoder::new(std::io::Cursor::new(d)); p.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA); let mut r = p.read_info().ok()?; let mut b = vec![0; r.output_buffer_size()?]; let i = r.next_frame(&mut b).ok()?; b.truncate(i.buffer_size()); (i.color_type == png::ColorType::Rgba).then_some((i.width, i.height, b)) }
fn icon() -> Option<winit::icon::Icon> { let (w, h, px) = png(include_bytes!("../../assets/icon-64.png"))?; winit::icon::RgbaIcon::new(px, w, h).ok().map(Into::into) }
fn icon_of(c: egui::CursorIcon) -> Option<CursorIcon> {
    use egui::CursorIcon as E;
    Some(match c { E::None => return None, E::PointingHand => CursorIcon::Pointer, E::Text => CursorIcon::Text, E::ResizeHorizontal | E::ResizeEast | E::ResizeWest => CursorIcon::EwResize, E::ResizeColumn => CursorIcon::ColResize, E::ResizeVertical => CursorIcon::NsResize, E::ResizeNeSw => CursorIcon::NeswResize, E::ResizeNwSe => CursorIcon::NwseResize, E::Grab => CursorIcon::Grab, E::Grabbing => CursorIcon::Grabbing, E::Move => CursorIcon::Move, E::Crosshair => CursorIcon::Crosshair, E::NotAllowed => CursorIcon::NotAllowed, E::Alias => CursorIcon::Alias, _ => CursorIcon::Default })
}
fn egui_key(e: &KeyEvent) -> Option<egui::Key> {
    use egui::Key as K;
    Some(match e.key_without_modifiers.as_ref() {
        Key::Named(n) => match n { NamedKey::ArrowDown => K::ArrowDown, NamedKey::ArrowLeft => K::ArrowLeft, NamedKey::ArrowRight => K::ArrowRight, NamedKey::ArrowUp => K::ArrowUp, NamedKey::Escape => K::Escape, NamedKey::Tab => K::Tab, NamedKey::Backspace => K::Backspace, NamedKey::Enter => K::Enter, NamedKey::Delete => K::Delete, NamedKey::Home => K::Home, NamedKey::End => K::End, NamedKey::PageUp => K::PageUp, NamedKey::PageDown => K::PageDown, NamedKey::F1 => K::F1, NamedKey::F2 => K::F2, _ => return None },
        Key::Character(" ") => K::Space,
        Key::Character(c) => K::from_name(&c.to_uppercase())?,
        _ => return None,
    })
}
