//! A picture of the screen, taken the moment it is asked for, cut to size and drawn on right there.
//! A program of its own for that short while, so it opens at once and leaves nothing behind.
use crate::{brand, desk, door, i18n::{self, tr}, settings::Settings, shell::{self, Face, Stage, Win}, ui::{icons::*, motion, theme::*, widgets::*}};
use egui::{Align2, Color32, CursorIcon, Id as Eid, Key, Order, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use outtake_engine::store;
use outtake_record::{disk, still::{self, Image}};
use std::{path::PathBuf, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tool { Move, Pen, Arrow, Line, Box, Round, Mark, Text, Number, Blur }
const TOOLS: [(Tool, Icon, &str, Key); 10] = [(Tool::Move, POINTER, "Move", Key::V), (Tool::Pen, PENCIL, "Pen", Key::P), (Tool::Arrow, ARROW, "Arrow", Key::A), (Tool::Line, SLASH, "Line", Key::L), (Tool::Box, BOX, "Frame", Key::R), (Tool::Round, CIRCLE, "Circle", Key::O), (Tool::Mark, HIGHLIGHTER, "Highlighter", Key::H), (Tool::Text, TYPE, "Text", Key::T), (Tool::Number, NUMBER, "Number", Key::N), (Tool::Blur, BLOCKS, "Blur out", Key::B)];
const INKS: [Color32; 6] = [Color32::from_rgb(242, 66, 54), Color32::from_rgb(255, 205, 40), Color32::from_rgb(52, 199, 105), Color32::from_rgb(58, 146, 255), Color32::from_rgb(250, 250, 248), Color32::from_rgb(20, 21, 22)];

pub fn names() -> Vec<&'static str> { TOOLS.iter().map(|t| t.2).collect() }

/// Something drawn. All places count in dots of the picture.
#[derive(Clone, PartialEq, Debug)]
struct Item { what: What, ink: Color32, size: f32 }
#[derive(Clone, PartialEq, Debug)]
enum What { Pen(Vec<Pos2>), Mark(Vec<Pos2>), Arrow(Pos2, Pos2), Line(Pos2, Pos2), Box(Pos2, Pos2), Round(Pos2, Pos2), Blur(Pos2, Pos2), Text(Pos2, String), Number(Pos2, usize) }
/// From the picture to the screen.
#[derive(Clone, Copy)]
struct To { k: f32, o: Pos2 }
impl To {
    fn p(self, q: Pos2) -> Pos2 { self.o + q.to_vec2() * self.k }
    fn r(self, a: Pos2, b: Pos2) -> Rect { Rect::from_two_pos(self.p(a), self.p(b)) }
    fn back(self, q: Pos2) -> Pos2 { ((q - self.o) / self.k).to_pos2() }
}
/// A line through these points without corners.
fn smooth(v: &[Pos2]) -> Vec<Pos2> {
    if v.len() < 3 { return v.to_vec(); }
    let at = |i: isize| v[i.clamp(0, v.len() as isize - 1) as usize].to_vec2();
    let mut out = vec![v[0]];
    for i in 0..v.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for s in 1..=4 { let u = s as f32 / 4.0; out.push((0.5 * ((2.0 * b) + (c - a) * u + (2.0 * a - 5.0 * b + 4.0 * c - d) * u * u + (3.0 * b - a - 3.0 * c + d) * u * u * u)).to_pos2()); }
    }
    out
}
impl Item {
    fn paint(&self, p: &Painter, to: To, blocks: Option<egui::TextureId>, (w, h): (f32, f32)) {
        let s = self.size * to.k;
        let under = Color32::from_black_alpha(66);
        let rim = 1.3f32.max(s * 0.12);
        let line = |v: Vec<Pos2>, wide: f32, c: Color32| {
            if let (Some(a), Some(b)) = (v.first(), v.last()) { p.circle_filled(*a, wide * 0.5, c); p.circle_filled(*b, wide * 0.5, c); }
            if v.len() > 1 { p.add(egui::Shape::line(v, Stroke::new(wide, c))); }
        };
        match &self.what {
            What::Pen(v) => { let v: Vec<Pos2> = smooth(v).into_iter().map(|q| to.p(q)).collect(); line(v, s, self.ink); }
            What::Mark(v) => { let v: Vec<Pos2> = smooth(v).into_iter().map(|q| to.p(q)).collect(); if v.len() > 1 { p.add(egui::Shape::line(v, Stroke::new(s * 4.2, self.ink.gamma_multiply(0.36)))); } }
            What::Line(a, b) => { let v = vec![to.p(*a), to.p(*b)]; p.add(egui::Shape::line(v.clone(), Stroke::new(s + rim * 2.0, under))); line(v, s, self.ink); }
            What::Arrow(a, b) => {
                let (a, b) = (to.p(*a), to.p(*b));
                let d = b - a;
                let long = d.length();
                if long < 1.0 { return; }
                let u = d / long;
                let n = vec2(-u.y, u.x);
                let head = (s * 4.2).min(long * 0.6);
                let neck = b - u * head * 0.82;
                for (g, c) in [(rim, under), (0.0, self.ink)] {
                    // The shaft grows towards the head, which gives it a direction even when it is short.
                    p.add(egui::Shape::convex_polygon(vec![a + n * (s * 0.22 + g), neck + n * (s * 0.55 + g), neck - n * (s * 0.55 + g), a - n * (s * 0.22 + g)], c, Stroke::NONE));
                    let wing = head * 0.52 + g;
                    p.add(egui::Shape::convex_polygon(vec![b + u * g * 1.6, b - u * (head + g) + n * wing, neck, b - u * (head + g) - n * wing], c, Stroke::NONE));
                }
            }
            What::Box(a, b) => { let r = to.r(*a, *b); let c = (s * 0.9).min(r.width().min(r.height()) * 0.3); p.rect_stroke(r, c, Stroke::new(s + rim * 2.0, under), StrokeKind::Middle); p.rect_stroke(r, c, Stroke::new(s, self.ink), StrokeKind::Middle); }
            What::Round(a, b) => { let r = to.r(*a, *b); for (g, c) in [(rim * 2.0, under), (0.0, self.ink)] { p.add(egui::Shape::Ellipse(egui::epaint::EllipseShape { center: r.center(), radius: r.size() * 0.5, fill: Color32::TRANSPARENT, stroke: Stroke::new(s + g, c), angle: 0.0 })); } }
            What::Blur(a, b) => { let r = to.r(*a, *b); let q = Rect::from_two_pos(*a, *b); if let Some(t) = blocks { p.image(t, r, Rect::from_min_max(pos2(q.left() / w, q.top() / h), pos2(q.right() / w, q.bottom() / h)), Color32::WHITE); } else { p.rect_filled(r, 0.0, Color32::from_gray(90)); } }
            What::Text(at, t) => {
                let f = letters(self.size) * to.k;
                let g = p.layout_no_wrap(t.clone(), bold(f), on(self.ink));
                let r = Rect::from_min_size(to.p(*at), g.size() + pad(f) * 2.0);
                p.rect_filled(r.expand(rim), f * 0.32 + rim, under);
                p.rect_filled(r, f * 0.32, self.ink);
                p.galley(r.min + pad(f), g, on(self.ink));
            }
            What::Number(at, n) => {
                let r = (self.size * 2.6 + 9.0) * to.k;
                let c = to.p(*at);
                p.circle_filled(c, r + rim, under);
                p.circle_filled(c, r, self.ink);
                p.text(c, Align2::CENTER_CENTER, n.to_string(), bold(r * 1.15), on(self.ink));
            }
        }
    }
    fn points(&mut self) -> Vec<&mut Pos2> { match &mut self.what { What::Pen(v) | What::Mark(v) => v.iter_mut().collect(), What::Arrow(a, b) | What::Line(a, b) | What::Box(a, b) | What::Round(a, b) | What::Blur(a, b) => vec![a, b], What::Text(a, _) | What::Number(a, _) => vec![a] } }
    fn shift(&mut self, d: Vec2) { for p in self.points() { *p += d; } }
    fn around(&self) -> Rect {
        match &self.what {
            What::Pen(v) | What::Mark(v) => Rect::from_points(v).expand(self.size),
            What::Arrow(a, b) | What::Line(a, b) | What::Box(a, b) | What::Round(a, b) | What::Blur(a, b) => Rect::from_two_pos(*a, *b).expand(self.size),
            What::Text(a, t) => { let f = letters(self.size); let n = t.lines().map(|l| l.chars().count()).max().unwrap_or(1); Rect::from_min_size(*a, vec2(n as f32 * f * 0.58, t.lines().count().max(1) as f32 * f * 1.25) + pad(f) * 2.0) }
            What::Number(a, _) => Rect::from_center_size(*a, Vec2::splat(self.size * 5.2 + 18.0)),
        }
    }
    /// Too small to have been meant.
    fn slip(&self) -> bool { match &self.what { What::Pen(v) | What::Mark(v) => v.is_empty(), What::Arrow(a, b) | What::Line(a, b) => a.distance(*b) < 4.0, What::Box(a, b) | What::Round(a, b) | What::Blur(a, b) => (a.x - b.x).abs() < 3.0 || (a.y - b.y).abs() < 3.0, What::Text(_, t) => t.trim().is_empty(), What::Number(..) => false } }
}
fn letters(size: f32) -> f32 { 12.0 + size * 2.6 }
fn pad(f: f32) -> Vec2 { vec2(f * 0.42, f * 0.2) }
fn on(ink: Color32) -> Color32 { let l = ink.r() as f32 * 0.3 + ink.g() as f32 * 0.59 + ink.b() as f32 * 0.11; if l > 150.0 { Color32::from_rgb(24, 25, 26) } else { Color32::WHITE } }
/// The picture in coarse squares: what was written there can't be read back out of it.
fn coarse(i: &Image) -> (egui::ColorImage, usize) {
    let b = (i.h / 80).max(12);
    let (w, h) = (i.w.div_ceil(b), i.h.div_ceil(b));
    let mut v = Vec::with_capacity(w * h);
    for y in 0..h { for x in 0..w {
        let (mut s, mut n) = ([0u32; 3], 0);
        for py in (y * b..((y + 1) * b).min(i.h)).step_by(2) { for px in (x * b..((x + 1) * b).min(i.w)).step_by(2) { let o = (py * i.w + px) * 4; for c in 0..3 { s[c] += i.rgba[o + c] as u32; } n += 1; } }
        let n = n.max(1);
        v.push(Color32::from_rgb((s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8));
    } }
    (egui::ColorImage::new([w, h], v), b)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag { New(Pos2), Side(i8, i8), Area(Pos2, Rect), Draw, Thing(usize, Pos2) }
struct Still {
    st: Stage, img: Image, tex: Option<(egui::TextureHandle, egui::TextureHandle, usize)>, area: Option<Rect>, items: Vec<Item>, past: Vec<Vec<Item>>, next: Vec<Vec<Item>>,
    tool: Tool, ink: usize, size: usize, drag: Option<Drag>, sel: Option<usize>, typing: Option<(Pos2, String, bool)>, bye: Option<(Instant, String, bool)>, from: Instant,
}
/// Takes a picture and opens it for drawing. `wait` gives a window time to step aside.
pub fn run(wait: Duration) {
    std::thread::sleep(wait);
    let set = Settings::load();
    i18n::set(set.lang);
    motion::set_calm(set.calm);
    let (img, at) = match still::take() {
        Ok(x) => x,
        Err(e) if e == "no" => return,
        Err(e) => { desk::tell(tr("The picture could not be taken"), i18n::find(&e)); return; }
    };
    let look = shell::Look { title: format!("{} {}", brand::NAME, tr("Screenshot")), size: [img.w as f32, img.h as f32], min: [320.0, 200.0], fixed: true, top: true, maximized: false, cover: Some(at) };
    let mem: (u8, u8) = store::load("still.json");
    let r = shell::run(look, move |st| Box::new(Still { st, img, tex: None, area: None, items: vec![], past: vec![], next: vec![], tool: Tool::Arrow, ink: (mem.0 as usize).min(5), size: if mem.1 == 0 { 1 } else { (mem.1 as usize - 1).min(2) }, drag: None, sel: None, typing: None, bye: None, from: Instant::now() }));
    if let Err(e) = r { eprintln!("{}: {e}", brand::NAME); }
}
/// Opens that in a program of its own, after so many thousandths of a second.
pub fn open(wait: u32) { if let Ok(me) = std::env::current_exe() { let _ = std::process::Command::new(me).args(["--still", &wait.to_string()]).spawn(); } }
/// The program that keeps the picture for whoever pastes it.
#[cfg(target_os = "linux")]
pub fn hold(f: &std::path::Path) {
    let Ok(png) = std::fs::read(f) else { return };
    let _ = std::fs::remove_file(f);
    let r = still::hold(png, || { use std::io::Write; println!("ok"); let _ = std::io::stdout().flush(); });
    if let Err(e) = r { println!("{e}"); }
}
fn folder() -> PathBuf { store::pictures().join(brand::NAME) }

impl Still {
    fn whole(&self) -> Rect { Rect::from_min_size(Pos2::ZERO, vec2(self.img.w as f32, self.img.h as f32)) }
    fn wide(&self) -> f32 { [3.0, 6.0, 11.0][self.size] * (self.img.h as f32 / 1080.0).max(0.7) }
    fn keep(&mut self) { self.past.push(self.items.clone()); self.next.clear(); if self.past.len() > 200 { self.past.remove(0); } }
    fn undo(&mut self) { if let Some(v) = self.past.pop() { self.next.push(std::mem::replace(&mut self.items, v)); self.sel = None; } }
    fn redo(&mut self) { if let Some(v) = self.next.pop() { self.past.push(std::mem::replace(&mut self.items, v)); self.sel = None; } }
    /// Puts the text down that is being written.
    fn put_text(&mut self) { if let Some((at, s, _)) = self.typing.take() { let i = Item { what: What::Text(at, s.trim_end().into()), ink: INKS[self.ink], size: self.wide() }; if !i.slip() { self.keep(); self.items.push(i); } } }
    /// The finished picture.
    fn flat(&mut self) -> Result<Image, String> {
        self.put_text();
        let r = self.area.unwrap_or(self.whole()).intersect(self.whole());
        let (x, y) = (r.left().round() as usize, r.top().round() as usize);
        let base = self.img.part(x, y, (r.right().round() as usize).saturating_sub(x).max(1), (r.bottom().round() as usize).saturating_sub(y).max(1));
        if self.items.is_empty() { return Ok(base); }
        // The same painter as on the screen, one dot for one dot.
        let g = &self.st.gpu;
        let ctx = egui::Context::default();
        crate::ui::theme::setup(&ctx);
        ctx.set_pixels_per_point(1.0);
        let near = egui::TextureOptions::NEAREST;
        let t = ctx.load_texture("base", egui::ColorImage::from_rgba_unmultiplied([base.w, base.h], &base.rgba), near);
        let (c, b) = coarse(&self.img);
        let edge = (c.width() * b, c.height() * b);
        let c = ctx.load_texture("coarse", c, near);
        let size = vec2(base.w as f32, base.h as f32);
        let to = To { k: 1.0, o: pos2(-(x as f32), -(y as f32)) };
        let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), max_texture_side: Some(g.device.limits().max_texture_dimension_2d as usize), ..Default::default() };
        let mut out = Default::default();
        let mut paint = egui_wgpu::Renderer::new(&g.device, wgpu::TextureFormat::Rgba8Unorm, egui_wgpu::RendererOptions { dithering: false, ..Default::default() });
        // The letters are only there from the second time on.
        for _ in 0..2 {
            out = ctx.run_ui(input(), |ui| {
                let p = ui.ctx().layer_painter(egui::LayerId::background());
                p.image(t.id(), Rect::from_min_size(Pos2::ZERO, size), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                for i in &self.items { i.paint(&p, to, Some(c.id()), (edge.0 as f32, edge.1 as f32)); }
            });
            for (id, d) in &out.textures_delta.set { for d in d { paint.update_texture(&g.device, &g.queue, *id, d); } }
        }
        let jobs = ctx.tessellate(out.shapes, 1.0);
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [base.w as u32, base.h as u32], pixels_per_point: 1.0 };
        let ext = wgpu::Extent3d { width: base.w as u32, height: base.h as u32, depth_or_array_layers: 1 };
        let target = g.device.create_texture(&wgpu::TextureDescriptor { label: None, size: ext, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
        let row = (base.w as u32 * 4).next_multiple_of(256);
        let buf = g.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: row as u64 * base.h as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut e = g.device.create_command_encoder(&Default::default());
        let more = paint.update_buffers(&g.device, &g.queue, &mut e, &jobs, &screen);
        {
            let view = target.create_view(&Default::default());
            let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], ..Default::default() }).forget_lifetime();
            paint.render(&mut p, &jobs, &screen);
        }
        e.copy_texture_to_buffer(target.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, ext);
        g.queue.submit(more.into_iter().chain([e.finish()]));
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r.is_ok()); });
        g.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        if !rx.recv().unwrap_or(false) { return Err("the graphics card gave nothing back".into()); }
        let d = buf.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let mut rgba = Vec::with_capacity(base.w * base.h * 4);
        for l in d.chunks(row as usize) { rgba.extend_from_slice(&l[..base.w * 4]); }
        for p in rgba.chunks_exact_mut(4) { p[3] = 255; }
        Ok(Image { w: base.w, h: base.h, rgba })
    }
    fn end(&mut self, r: Result<String, String>) { self.bye = Some(match r { Ok(s) => (Instant::now(), s, false), Err(e) => (Instant::now(), i18n::find(&e).to_string(), true) }); }
    fn write(&mut self) -> Result<PathBuf, String> {
        let i = self.flat()?;
        let dir = folder();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let t = disk::clock();
        let stem = format!("{} {:04}-{:02}-{:02} {:02}.{:02}.{:02}", brand::NAME, t[0], t[1], t[2], t[3], t[4], t[5]);
        let mut f = dir.join(format!("{stem}.png"));
        let mut n = 2;
        while f.exists() { f = dir.join(format!("{stem} {n}.png")); n += 1; }
        store::write(&f, &i.png()?).map_err(|e| e.to_string())?;
        Ok(f)
    }
    fn save(&mut self) { let r = self.write().map(|f| format!("{} {}", tr("Saved in"), f.parent().unwrap_or(&f).display())); self.end(r); }
    fn into_video(&mut self) {
        let r = self.write().and_then(|f| { let f = f.display().to_string(); if !door::knock("editor", &format!("take {f}")) { let me = std::env::current_exe().map_err(|e| e.to_string())?; std::process::Command::new(me).args(["--take", &f]).spawn().map_err(|e| e.to_string())?; } Ok(tr("It is in the video").to_string()) });
        self.end(r);
    }
    fn copy(&mut self) {
        let r = self.flat().and_then(|i| {
            #[cfg(windows)]
            { still::copy(&i) }
            #[cfg(not(windows))]
            {
                use std::io::BufRead;
                let f = store::cache().join(format!("copy-{}.png", std::process::id()));
                store::write(&f, &i.png()?).map_err(|e| e.to_string())?;
                let me = std::env::current_exe().map_err(|e| e.to_string())?;
                let mut c = std::process::Command::new(me).arg("--hold").arg(&f).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().map_err(|e| e.to_string())?;
                let o = c.stdout.take().unwrap();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || { let mut l = String::new(); let _ = std::io::BufReader::new(o).read_line(&mut l); let _ = tx.send(l); });
                match rx.recv_timeout(Duration::from_secs(4)) { Ok(l) if l.trim() == "ok" => Ok(()), Ok(l) => Err(if l.trim().is_empty() { "The clipboard is busy".into() } else { l.trim().to_string() }), Err(_) => { let _ = c.kill(); Err("The clipboard is busy".into()) } }
            }
        });
        self.end(r.map(|_| tr("Copied").to_string()));
    }
    fn keys(&mut self, ui: &Ui, win: &mut Win) {
        if self.typing.is_some() { return; }
        // Each press with what was held down with it: by the time of the picture that may be let go already.
        for (k, m) in ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, modifiers, .. } = e { Some((*key, *modifiers)) } else { None }).collect::<Vec<_>>()) { self.key(k, m.command, m.shift, win); }
    }
    fn key(&mut self, key: Key, cmd: bool, shift: bool, win: &mut Win) {
        let hit = |k: Key| k == key;
        if hit(Key::Escape) { if self.drag.is_some() { if self.drag == Some(Drag::Draw) { self.items.pop(); self.past.pop(); } self.drag = None; } else if self.sel.is_some() { self.sel = None; } else if self.area.is_some() && self.items.is_empty() { self.area = None; } else { win.close = true; } return; }
        if self.area.is_none() { if hit(Key::Enter) || (cmd && hit(Key::A)) { self.area = Some(self.whole()); } return; }
        if hit(Key::Enter) || (cmd && hit(Key::C)) { self.copy(); return; }
        if cmd && hit(Key::S) { self.save(); return; }
        if cmd && hit(Key::Z) { if shift { self.redo(); } else { self.undo(); } }
        if cmd && hit(Key::Y) { self.redo(); }
        if hit(Key::Delete) || hit(Key::Backspace) { if let Some(i) = self.sel.take() && i < self.items.len() { self.keep(); self.items.remove(i); } }
        if !cmd { for t in TOOLS { if hit(t.3) { self.tool = t.0; self.sel = None; } } }
        for (k, i) in [(Key::Num1, 0), (Key::Num2, 1), (Key::Num3, 2)] { if hit(k) { self.size = i; } }
    }
}
/// Straight up, across, or slanted by half.
fn straight(a: Pos2, b: Pos2) -> Pos2 { let d = b - a; let n = (d.angle() / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4; a + Vec2::angled(n) * d.length() }
fn square(a: Pos2, b: Pos2) -> Pos2 { let d = b - a; let m = d.x.abs().max(d.y.abs()); a + vec2(m.copysign(d.x), m.copysign(d.y)) }

impl Face for Still {
    fn show(&mut self, ui: &mut Ui, win: &mut Win) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        // After a mistake the drawing goes on: nothing that was drawn is lost.
        if self.bye.as_ref().is_some_and(|b| b.2 && b.0.elapsed().as_secs_f32() > 6.0) { self.bye = None; }
        if self.tex.is_none() {
            let o = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR };
            let (c, b) = coarse(&self.img);
            self.tex = Some((ctx.load_texture("screen", egui::ColorImage::from_rgba_unmultiplied([self.img.w, self.img.h], &self.img.rgba), o), ctx.load_texture("coarse", c, egui::TextureOptions::NEAREST), b));
        }
        let (tex, blocks, b) = self.tex.as_ref().map(|t| (t.0.id(), t.1.id(), vec2((t.1.size()[0] * t.2) as f32, (t.1.size()[1] * t.2) as f32))).unwrap();
        let whole = self.whole();
        let k = (full.width() / whole.width()).min(full.height() / whole.height());
        let to = To { k, o: (full.center() - whole.size() * k * 0.5).round() };
        let shown = Rect::from_min_size(to.o, whole.size() * k);
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, Color32::BLACK);
        p.image(tex, shown, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);

        // ---- what the hand does ----
        let resp = ui.interact(full, Eid::unique("still"), Sense::click_and_drag());
        let mouse = ctx.input(|i| i.pointer.latest_pos());
        let shift = ctx.input(|i| i.modifiers.shift);
        let inside = |q: Pos2| to.back(q).clamp(whole.min, whole.max);
        let side = |r: Rect, q: Pos2| -> Option<Drag> { let g = 9.0; if !r.expand(g).contains(q) { return None; } let f = |v: f32, a: f32, z: f32| if (v - a).abs() < g { -1i8 } else if (v - z).abs() < g { 1 } else { 0 }; let (x, y) = (f(q.x, r.left(), r.right()), f(q.y, r.top(), r.bottom())); (x != 0 || y != 0).then_some(Drag::Side(x, y)) };
        if self.bye.is_none() { self.keys(ui, win); }
        let area = self.area.map(|a| to.r(a.min, a.max));
        // How the pointer looks.
        if self.bye.is_none() && let Some(q) = mouse && resp.hovered() {
            let c = match (self.drag, area) {
                (Some(Drag::New(_)), _) | (None, None) => CursorIcon::Crosshair,
                (Some(Drag::Area(..) | Drag::Thing(..)), _) => CursorIcon::Grabbing,
                (d, Some(a)) => match d.filter(|d| matches!(d, Drag::Side(..))).or_else(|| if self.drag.is_none() { side(a, q) } else { None }) {
                    Some(Drag::Side(x, y)) => match (x, y) { (0, _) => CursorIcon::ResizeVertical, (_, 0) => CursorIcon::ResizeHorizontal, (a, b) if a == b => CursorIcon::ResizeNwSe, _ => CursorIcon::ResizeNeSw },
                    _ => if self.tool == Tool::Move { if self.under(inside(q)).is_some() { CursorIcon::Move } else { CursorIcon::Grab } } else if a.contains(q) { if self.tool == Tool::Text { CursorIcon::Text } else { CursorIcon::Crosshair } } else { CursorIcon::Default },
                },
                _ => CursorIcon::Default,
            };
            ctx.set_cursor_icon(c);
        }
        let press = ctx.input(|i| i.pointer.primary_pressed()) && resp.contains_pointer();
        if press && let Some((_, _, bad)) = &self.bye { if *bad { self.bye = None; } else { win.close = true; } }
        else if press && let Some(q) = mouse {
            let at = inside(q);
            let had = self.typing.is_some();
            self.put_text();
            match area {
                None => self.drag = Some(Drag::New(at)),
                Some(a) => {
                    if let Some(d) = side(a, q) { self.drag = Some(d); }
                    else if self.tool == Tool::Move || !a.contains(q) {
                        self.sel = if self.tool == Tool::Move { self.under(at) } else { None };
                        if let Some(i) = self.sel { self.keep(); self.drag = Some(Drag::Thing(i, at)); } else if a.contains(q) { self.drag = Some(Drag::Area(at, self.area.unwrap())); }
                        else if self.items.is_empty() { self.drag = Some(Drag::New(at)); }
                    }
                    else if self.tool == Tool::Text { if !had { self.typing = Some((at - vec2(0.0, letters(self.wide()) * 0.7), String::new(), true)); } }
                    else {
                        let what = match self.tool { Tool::Pen => What::Pen(vec![at]), Tool::Mark => What::Mark(vec![at]), Tool::Arrow => What::Arrow(at, at), Tool::Line => What::Line(at, at), Tool::Box => What::Box(at, at), Tool::Round => What::Round(at, at), Tool::Blur => What::Blur(at, at), _ => What::Number(at, 1 + self.items.iter().filter(|i| matches!(i.what, What::Number(..))).count()) };
                        self.keep();
                        self.items.push(Item { what, ink: INKS[self.ink], size: self.wide() });
                        self.drag = Some(Drag::Draw);
                    }
                }
            }
        }
        let down = ctx.input(|i| i.pointer.primary_down());
        if let (Some(d), Some(q)) = (self.drag, mouse) {
            let at = inside(q);
            match d {
                Drag::New(a) => { let b = if shift { square(a, at) } else { at }; let r = Rect::from_two_pos(a.floor(), b.ceil()).intersect(whole); if !down { if r.width() < 6.0 || r.height() < 6.0 { if self.area.is_some_and(|a| a.width() < 6.0 || a.height() < 6.0) || area.is_none() { self.area = Some(whole); } } else { self.area = Some(r); } } else if r.width() >= 6.0 && r.height() >= 6.0 { self.area = Some(r); } }
                Drag::Side(x, y) => if let Some(a) = &mut self.area { if x < 0 { a.min.x = at.x.floor().min(a.max.x - 8.0); } if x > 0 { a.max.x = at.x.ceil().max(a.min.x + 8.0); } if y < 0 { a.min.y = at.y.floor().min(a.max.y - 8.0); } if y > 0 { a.max.y = at.y.ceil().max(a.min.y + 8.0); } },
                Drag::Area(from, was) => { let d = (at - from).clamp(whole.min - was.min, whole.max - was.max); self.area = Some(was.translate(d.round())); }
                Drag::Thing(i, from) => { if let Some(x) = self.items.get_mut(i) { x.shift(at - from); } self.drag = Some(Drag::Thing(i, at)); }
                Drag::Draw => if let Some(i) = self.items.last_mut() { match &mut i.what {
                    What::Pen(v) | What::Mark(v) => if shift && v.len() > 1 { v.truncate(1); let b = straight(v[0], at); v.push(b); } else if v.last().is_none_or(|l| l.distance(at) > 2.5) { v.push(at); },
                    What::Arrow(a, b) | What::Line(a, b) => *b = if shift { straight(*a, at) } else { at },
                    What::Box(a, b) | What::Round(a, b) | What::Blur(a, b) => *b = if shift { square(*a, at) } else { at },
                    What::Number(a, _) => *a = at,
                    What::Text(..) => {}
                } },
            }
            if !down { if d == Drag::Draw && self.items.last().is_some_and(|i| i.slip()) { self.items.pop(); self.past.pop(); } self.drag = None; }
        }

        // ---- what there is to see ----
        let dim = 0.5 * motion::soft(self.from.elapsed().as_secs_f32() / 0.16);
        if self.from.elapsed().as_secs_f32() < 0.2 { ctx.request_repaint(); }
        let shade = Color32::from_black_alpha((dim * 255.0) as u8);
        let area = self.area.map(|a| to.r(a.min, a.max));
        for i in &self.items { i.paint(&p, to, Some(blocks), (b.x, b.y)); }
        if let Some(a) = area {
            for r in [Rect::from_min_max(full.min, pos2(full.right(), a.top())), Rect::from_min_max(pos2(full.left(), a.bottom()), full.max), Rect::from_min_max(pos2(full.left(), a.top()), a.left_bottom()), Rect::from_min_max(a.right_top(), pos2(full.right(), a.bottom()))] { p.rect_filled(r, 0.0, shade); }
            if self.bye.is_none() {
                p.rect_stroke(a, 0.0, Stroke::new(1.0, Color32::from_black_alpha(110)), StrokeKind::Outside);
                p.rect_stroke(a.expand(1.0), 0.0, Stroke::new(1.4, ON), StrokeKind::Outside);
                for (x, y) in [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (0.0, 0.5), (1.0, 0.5), (0.0, 1.0), (0.5, 1.0), (1.0, 1.0)] { let c = a.min + a.size() * vec2(x, y); if a.width() > 40.0 && a.height() > 40.0 || (x != 0.5 && y != 0.5) { p.circle(c, 4.6, ON, Stroke::new(1.0, Color32::from_black_alpha(130))); } }
            }
            if let Some(i) = self.sel.and_then(|i| self.items.get(i)) { let r = i.around(); let r = to.r(r.min, r.max); for s in egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.4, ON), 5.0, 4.0) { p.add(s); } }
        } else { p.rect_filled(full, 0.0, shade); }
        // While choosing: lines to aim by, and a glass to see single dots.
        let choosing = self.bye.is_none() && (area.is_none() || matches!(self.drag, Some(Drag::New(_) | Drag::Side(..))));
        if choosing && let Some(q) = mouse && ctx.input(|i| i.pointer.has_pointer()) {
            if area.is_none() { let s = Stroke::new(1.0, Color32::from_white_alpha(90)); p.hline(full.x_range(), q.y, s); p.vline(q.x, full.y_range(), s); }
            let at = inside(q);
            let (n, z) = (15.0, 8.0);
            let g = vec2(n * z, n * z);
            let mut o = q + vec2(22.0, 22.0);
            if o.x + g.x > full.right() - 8.0 { o.x = q.x - 22.0 - g.x; }
            if o.y + g.y + 26.0 > full.bottom() - 8.0 { o.y = q.y - 48.0 - g.y; }
            let r = Rect::from_min_size(o, g);
            let c = pos2(at.x.floor() + 0.5, at.y.floor() + 0.5);
            let uv = Rect::from_center_size(pos2(c.x / whole.width(), c.y / whole.height()), vec2(n / whole.width(), n / whole.height()));
            let t = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Eid::unique("glass")));
            t.add(shadow().as_shape(r, 10.0));
            t.rect_filled(r, 10.0, Color32::BLACK);
            t.add(egui::epaint::RectShape::filled(r, 10.0, Color32::WHITE).with_texture(tex, uv));
            t.rect_stroke(Rect::from_center_size(r.center(), Vec2::splat(z)), 1.0, Stroke::new(1.4, HEAD), StrokeKind::Outside);
            t.rect_stroke(r, 10.0, Stroke::new(1.5, ON), StrokeKind::Outside);
            let s = self.area.map_or(format!("{} , {}", at.x as i32, at.y as i32), |a| format!("{} × {}", a.width() as i32, a.height() as i32));
            tag(&t, pos2(r.center().x, r.bottom() + 16.0), &s);
        } else if let (Some(a), Some(px), None) = (area, self.area, &self.bye) && self.items.is_empty() { tag(&p, pos2(a.left() + 46.0, if a.top() > 34.0 { a.top() - 18.0 } else { a.top() + 20.0 }), &format!("{} × {}", px.width() as i32, px.height() as i32)); }
        if area.is_none() && self.bye.is_none() { tag(&p, pos2(full.center().x, full.bottom() - 52.0), tr("Drag over what you want. Click or press Enter for the whole screen. Esc to leave.")); }

        // The text that is being written.
        if let Some((at, mut s, fresh)) = self.typing.take() {
            let f = letters(self.wide()) * k;
            let ink = INKS[self.ink];
            let g = p.layout_no_wrap(if s.is_empty() { " ".into() } else { s.clone() }, bold(f), on(ink));
            let r = Rect::from_min_size(to.p(at), vec2(g.size().x.max(f * 0.4) + 3.0, g.size().y) + pad(f) * 2.0);
            p.rect_filled(r, f * 0.32, ink);
            let id = Eid::unique("still-text");
            let e = ui.put(Rect::from_min_size(r.min + pad(f), vec2(4000.0, r.height())), egui::TextEdit::multiline(&mut s).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(bold(f)).text_color(on(ink)).desired_rows(1).desired_width(4000.0).return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter)));
            if fresh { e.request_focus(); }
            let (esc, enter) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter) && !i.modifiers.shift));
            if esc { } else { self.typing = Some((at, s, false)); if enter { self.put_text(); } }
        }
        if let Some(a) = area && self.bye.is_none() && !matches!(self.drag, Some(Drag::New(_) | Drag::Side(..) | Drag::Area(..))) { self.bar(&ctx, full, a, win); }
        if let Some((t, s, bad)) = &self.bye {
            let left = t.elapsed().as_secs_f32();
            let stay = if *bad { 6.0 } else if s.len() > 20 { 1.5 } else { 0.7 };
            if left > stay && !*bad { win.close = true; } else { ctx.request_repaint(); }
            let u = motion::soft(left / 0.18);
            let t = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Eid::unique("bye")));
            let g = t.layout(s.clone(), bold(15.0), TEXT, 700.0);
            let r = Rect::from_center_size(area.map_or(full.center(), |a| a.center()).clamp(full.min + vec2(200.0, 60.0), full.max - vec2(200.0, 60.0)) + vec2(0.0, 10.0 * (1.0 - u)), g.size() + vec2(76.0, 30.0));
            t.add(shadow().as_shape(r, 14.0));
            t.rect_filled(r, 14.0, PANEL.gamma_multiply(u));
            (if *bad { WARNING } else { CHECK }).paint(&t, pos2(r.left() + 28.0, r.center().y), 20.0, true, if *bad { WARN } else { GOOD }.gamma_multiply(u));
            t.galley(pos2(r.left() + 48.0, r.center().y - g.size().y * 0.5), g, TEXT);
        }
    }
    fn tick(&mut self) -> Option<Duration> { None }
    fn bye(&mut self, _: Vec2, _: bool) { store::keep("still.json", &(self.ink as u8, self.size as u8 + 1)); }
}
fn tag(p: &Painter, c: Pos2, s: &str) {
    let g = p.layout_no_wrap(s.into(), bold(12.5), TEXT);
    let r = Rect::from_center_size(c, g.size() + vec2(22.0, 12.0));
    p.rect_filled(r, r.height() * 0.5, Color32::from_black_alpha(205));
    p.galley(r.center() - g.size() * 0.5, g, TEXT);
}
impl Still {
    fn under(&self, q: Pos2) -> Option<usize> { self.items.iter().rposition(|i| i.around().expand(5.0).contains(q)) }
    fn bar(&mut self, ctx: &egui::Context, full: Rect, a: Rect, win: &mut Win) {
        let id = Eid::unique("still-bar");
        let size: Vec2 = ctx.data(|d| d.get_temp(id)).unwrap_or(vec2(560.0, 92.0));
        let x = (a.center().x - size.x * 0.5).clamp(full.left() + 10.0, (full.right() - size.x - 10.0).max(full.left() + 10.0));
        let y = if a.bottom() + size.y + 22.0 < full.bottom() { a.bottom() + 14.0 } else if a.top() - size.y - 22.0 > full.top() { a.top() - size.y - 14.0 } else { a.bottom().min(full.bottom()) - size.y - 18.0 };
        let u = motion::enter(ctx, id.with("in"), 0.0, 0.18);
        let r = egui::Area::new(id).order(Order::Foreground).fixed_pos(pos2(x, y + 8.0 * (1.0 - u))).constrain(false).show(ctx, |ui| {
            ui.set_opacity(u);
            card().show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 5.0);
                ui.horizontal(|ui| {
                    for (t, i, n, k) in TOOLS { if tool(ui, i, self.tool == t, 34.0, &format!("{}  {}", tr(n), k.name())).clicked() { self.put_text(); self.tool = t; self.sel = None; } }
                    gap(ui);
                    ui.add_enabled_ui(!self.past.is_empty(), |ui| if tool(ui, UNDO, false, 34.0, &format!("{}  Ctrl+Z", tr("Undo"))).clicked() { self.undo(); });
                    ui.add_enabled_ui(!self.next.is_empty(), |ui| if tool(ui, REDO, false, 34.0, &format!("{}  Ctrl+Shift+Z", tr("Redo"))).clicked() { self.redo(); });
                });
                ui.horizontal(|ui| {
                    for (i, c) in INKS.into_iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(24.0, 34.0), Sense::click());
                        let k = motion::ease(ui.ctx(), resp.id, self.ink == i, 0.14);
                        let h = motion::ease(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
                        ui.painter().circle(r.center(), 7.0 + h + k, c, Stroke::new(1.0, Color32::from_white_alpha(50)));
                        ui.painter().circle_stroke(r.center(), 10.5, Stroke::new(1.8, ON.gamma_multiply(k)));
                        if resp.clicked() { self.ink = i; if let Some(s) = self.sel && s < self.items.len() { self.keep(); self.items[s].ink = c; } }
                    }
                    gap(ui);
                    for i in 0..3 {
                        let (r, resp) = ui.allocate_exact_size(vec2(26.0, 34.0), Sense::click());
                        let k = motion::ease(ui.ctx(), resp.id, self.size == i, 0.14);
                        ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(26.0, 26.0)), 7.0, HOVER.gamma_multiply(k.max(if resp.hovered() { 0.5 } else { 0.0 })));
                        ui.painter().circle_filled(r.center(), 2.4 + i as f32 * 2.2, DIM.lerp_to_gamma(TEXT, k));
                        if resp.on_hover_text(format!("{}  {}", tr("Thickness"), i + 1)).clicked() { self.size = i; let w = self.wide(); if let Some(s) = self.sel && s < self.items.len() { self.keep(); self.items[s].size = w; } }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if tool(ui, X, false, 34.0, &format!("{}  Esc", tr("Close"))).clicked() { win.close = true; }
                        if button(ui, Some(COPY), tr("Copy"), true).on_hover_text("Enter").clicked() { self.copy(); }
                        if tool(ui, SAVE, false, 34.0, &format!("{}  Ctrl+S", tr("Save"))).clicked() { self.save(); }
                        if tool(ui, CLAPPERBOARD, false, 34.0, tr("Put it into the video")).clicked() { self.into_video(); }
                    });
                });
            });
        });
        ctx.data_mut(|d| d.insert_temp(id, r.response.rect.size()));
    }
}
fn gap(ui: &mut Ui) { let (r, _) = ui.allocate_exact_size(vec2(9.0, 34.0), Sense::hover()); ui.painter().vline(r.center().x, r.shrink2(vec2(0.0, 7.0)).y_range(), Stroke::new(1.0, LINE.lerp_to_gamma(HOVER, 0.6))); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_hidden_is_gone() {
        // A checkerboard of black and white dots: in squares it is one grey.
        let i = Image { w: 100, h: 60, rgba: (0..6000).flat_map(|n| { let v = if (n / 100 / 2 + n % 100 / 2) % 2 == 0 { 0 } else { 255 }; [v, v, v, 255] }).collect() };
        let (c, b) = coarse(&i);
        assert_eq!((b, c.width(), c.height()), (12, 9, 5));
        assert!(c.pixels[..8].iter().all(|p| (110..146).contains(&p.r())), "{:?}", &c.pixels[..8]);
    }
    #[test]
    fn slips_leave_nothing() {
        let i = |w| Item { what: w, ink: INKS[0], size: 6.0 };
        assert!(i(What::Arrow(pos2(5.0, 5.0), pos2(6.0, 6.0))).slip() && i(What::Text(Pos2::ZERO, "  ".into())).slip() && !i(What::Pen(vec![Pos2::ZERO])).slip());
        assert_eq!(square(Pos2::ZERO, pos2(-10.0, 4.0)), pos2(-10.0, 10.0));
        let s = straight(Pos2::ZERO, pos2(10.0, 0.6));
        assert!(s.y.abs() < 0.01 && s.x > 9.9);
    }
}
