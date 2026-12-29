//! Titles and subtitles: lines are laid out once, letters are drawn once, and then only moved.
use crate::gpu::Gpu;
use cosmic_text as ct;
use outtake_core::{Align, Spoken, T, Text, moves::{self, By, Move, Shift}};
use std::{collections::HashMap, hash::{Hash, Hasher}, rc::Rc};
use tiny_skia as sk;

/// The fonts that come along: they all know Vietnamese.
pub const FONTS: &[(&str, &[u8])] = &[
    ("Archivo Black", include_bytes!("../../../assets/fonts/t-archivoblack.ttf")), ("Mona Wide", include_bytes!("../../../assets/fonts/t-monawide.ttf")), ("Anton", include_bytes!("../../../assets/fonts/t-anton.ttf")), ("Archivo Narrow", include_bytes!("../../../assets/fonts/t-archivonarrow.ttf")),
    ("Montserrat", include_bytes!("../../../assets/fonts/t-montserrat.ttf")), ("Be Vietnam", include_bytes!("../../../assets/fonts/t-bevietnam.ttf")), ("Baloo", include_bytes!("../../../assets/fonts/t-baloo.ttf")), ("Bangers", include_bytes!("../../../assets/fonts/t-bangers.ttf")), ("Bungee", include_bytes!("../../../assets/fonts/t-bungee.ttf")),
    ("Dela Gothic", include_bytes!("../../../assets/fonts/t-dela.ttf")), ("Lobster", include_bytes!("../../../assets/fonts/t-lobster.ttf")), ("Patrick Hand", include_bytes!("../../../assets/fonts/t-patrick.ttf")), ("VT323", include_bytes!("../../../assets/fonts/t-vt323.ttf")), ("Playfair", include_bytes!("../../../assets/fonts/t-playfair.ttf")),
];

#[derive(Clone, Copy)]
struct Letter { /// The middle of its square, from the top left of the block; half its size.
    x: f32, y: f32, hw: f32, hh: f32, uv: [f32; 4], color: bool, /// The middle of the letter itself, which it turns around.
    cx: f32, cy: f32, n: u32, word: u32, line: u32 }
struct Line { x: f32, y: f32, w: f32, h: f32 }
/// A text laid out and drawn at one size.
struct Sheet { letters: Vec<Letter>, lines: Vec<Line>, words: Vec<(f32, f32, u32)>, count: [u32; 3], w: f32, h: f32, top: f32, tall: f32, atlas: wgpu::Texture, used: u64 }
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Quad { mid: [f32; 4], axes: [f32; 4], uv: [f32; 4], fill: [f32; 4], fill2: [f32; 4], edge: [f32; 4], shade: [f32; 4], more: [f32; 4] }
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uni { size: [f32; 2], off: [f32; 2], mode: f32, pad: f32, atlas: [f32; 2] }

pub struct Texts { fs: ct::FontSystem, swash: ct::SwashCache, system: bool, sheets: HashMap<u64, Rc<Sheet>>, pub(crate) pipe: Option<wgpu::RenderPipeline>, turn: u64 }
/// Where the block lies in its picture, and how large it is without the room around it.
pub struct Drawn { pub w: u32, pub h: u32 }

impl Texts {
    pub fn new() -> Texts {
        let mut db = ct::fontdb::Database::new();
        for (_, d) in FONTS { db.load_font_data(d.to_vec()); }
        Texts { fs: ct::FontSystem::new_with_locale_and_db("en-US".into(), db), swash: ct::SwashCache::new(), system: false, sheets: HashMap::new(), pipe: None, turn: 0 }
    }
    /// Offline rendering has no hover/scrub reuse across inactive titles.
    pub(crate) fn frame_mark(&self)->u64{self.turn}
    pub(crate) fn trim_frame(&mut self,mark:u64){self.sheets.retain(|_,s|s.used>mark);}
    /// The fonts of the computer. They are looked up only when somebody wants them.
    pub fn system(&mut self) { if !self.system { self.system = true; self.fs.db_mut().load_system_fonts(); let (l, db) = std::mem::replace(&mut self.fs, ct::FontSystem::new_with_locale_and_db(String::new(), ct::fontdb::Database::new())).into_locale_and_db(); self.fs = ct::FontSystem::new_with_locale_and_db(l, db); self.sheets.clear(); } }
    pub fn families(&mut self) -> Vec<String> { self.system(); let mut v: Vec<String> = self.fs.db_mut().faces().filter_map(|f| f.families.first().map(|n| n.0.clone())).filter(|n| !n.starts_with('.') && !FONTS.iter().any(|f| f.0 == n)).collect(); v.sort(); v.dedup(); v }

    fn sheet(&mut self, g: &Gpu, t: &Text, px: f32, wide: f32) -> Rc<Sheet> {
        let size = (t.size * px).clamp(2.0, 2000.0);
        let edge = t.edge.clamp(0.0, 1.0) * size;
        let blur = t.shadow_blur.clamp(0.0, 1.0) * size;
        let mut h = std::hash::DefaultHasher::new();
        (&t.s, &t.font, t.caps, t.align as u8, [size, edge, blur, t.gap, t.line, t.width * wide].map(f32::to_bits)).hash(&mut h);
        let key = h.finish();
        self.turn += 1;
        if let Some(s) = self.sheets.get_mut(&key) { if let Some(s) = Rc::get_mut(s) { s.used = self.turn; } return s.clone(); }
        // Letters that none of ours has, or a font from the computer.
        if !self.system && (!FONTS.iter().any(|f| f.0 == t.font) || t.s.chars().any(|c| c as u32 > 0x24f && !(0x300..0x330).contains(&(c as u32)) && !(0x1ea0..0x1efa).contains(&(c as u32)) && !(0x2010..0x2030).contains(&(c as u32)))) { self.system(); }
        let s = if t.caps { t.s.to_uppercase() } else { t.s.clone() };
        let mut b = ct::Buffer::new(&mut self.fs, ct::Metrics::new(size, size * t.line.clamp(0.5, 3.0)));
        let max = t.width * wide * px;
        b.set_size((max > size).then_some(max), None);
        b.set_wrap(ct::Wrap::WordOrGlyph);
        let attrs = ct::Attrs::new().family(ct::Family::Name(&t.font)).letter_spacing(t.gap);
        b.set_text(&s, &attrs, ct::Shaping::Advanced, Some(match t.align { Align::Left => ct::Align::Left, Align::Middle => ct::Align::Center, Align::Right => ct::Align::Right }));
        b.shape_until_scroll(&mut self.fs, false);
        let left = b.layout_runs().filter(|r| !r.glyphs.is_empty()).map(|r| r.glyphs.first().unwrap().x).fold(f32::MAX, f32::min);
        let left = if left == f32::MAX { 0.0 } else { left };
        let (mut letters, mut lines, mut words, mut cells) = (vec![], vec![], vec![], vec![]);
        let (mut right, mut n, mut word, mut line) = (0f32, 0u32, 0u32, 0u32);
        let mut bottom = 0f32;
        for r in b.layout_runs() {
            bottom = bottom.max(r.line_top + r.line_height);
            let Some(first) = r.glyphs.first() else { continue };
            let end = r.glyphs.last().unwrap();
            right = right.max(end.x + end.w - left);
            lines.push(Line { x: first.x - left, y: r.line_top, w: end.x + end.w - first.x, h: r.line_height });
            let mut space = true;
            for gl in r.glyphs {
                let blank = r.text[gl.start..gl.end].trim().is_empty();
                if blank { space = true; continue; }
                if space { words.push((gl.x - left, gl.x + gl.w - left, line)); word = words.len() as u32 - 1; space = false; }
                words[word as usize].1 = gl.x + gl.w - left;
                let ph = gl.physical((0.0, 0.0), 1.0);
                let (gx, gy) = (gl.x - left + gl.font_size * gl.x_offset, r.line_y - gl.font_size * gl.y_offset);
                let mut key = ph.cache_key;
                (key.x_bin, key.y_bin) = (ct::SubpixelBin::Zero, ct::SubpixelBin::Zero);
                cells.push((key, gx, gy, gl.w, n, word, line, r.line_y));
                n += 1;
            }
            line += 1;
        }
        // Every letter's picture: red its body, green body and edge, blue the soft shadow of both.
        let pad = (edge + blur * 1.5 + 2.0).ceil();
        let mut arts = vec![];
        for &(key, gx, gy, w, n, word, line, base) in &cells {
            let mid = (gx + w * 0.5, base - size * 0.33);
            let path = self.swash.get_outline_commands_uncached(&mut self.fs, key).and_then(|c| { let mut p = sk::PathBuilder::new(); for c in c.iter() { use ct::Command::*; match c { MoveTo(a) => p.move_to(a.x, -a.y), LineTo(a) => p.line_to(a.x, -a.y), QuadTo(a, b) => p.quad_to(a.x, -a.y, b.x, -b.y), CurveTo(a, b, c) => p.cubic_to(a.x, -a.y, b.x, -b.y, c.x, -c.y), Close => p.close() } } p.finish() });
            let art = if let Some(path) = path {
                let bo = path.bounds();
                let (x0, y0) = ((bo.left() + gx - pad).floor(), (bo.top() + gy - pad).floor());
                let (iw, ih) = ((bo.right() + gx + pad - x0).ceil() as u32 + 1, (bo.bottom() + gy + pad - y0).ceil() as u32 + 1);
                if iw > 4096 || ih > 4096 { continue; }
                let t = sk::Transform::from_translate(gx - x0, gy - y0);
                let (Some(mut fill), Some(mut full)) = (sk::Pixmap::new(iw, ih), sk::Pixmap::new(iw, ih)) else { continue };
                let paint = sk::Paint { anti_alias: true, shader: sk::Shader::SolidColor(sk::Color::WHITE), ..Default::default() };
                fill.fill_path(&path, &paint, sk::FillRule::Winding, t, None);
                full.fill_path(&path, &paint, sk::FillRule::Winding, t, None);
                if edge > 0.0 { full.stroke_path(&path, &paint, &sk::Stroke { width: edge * 2.0, line_join: sk::LineJoin::Round, ..Default::default() }, t, None); }
                let mut soft: Vec<u8> = full.pixels().iter().map(|p| p.alpha()).collect();
                if blur > 0.5 { blurred(&mut soft, iw as usize, ih as usize, blur * 0.5); }
                let data: Vec<u8> = fill.pixels().iter().zip(full.pixels()).zip(&soft).flat_map(|((a, b), s)| [a.alpha(), b.alpha(), *s, 0]).collect();
                Some((iw, ih, data, x0, y0, false))
            } else {
                // Picture letters.
                self.swash.get_image_uncached(&mut self.fs, key).and_then(|i| { let (w, h) = (i.placement.width, i.placement.height); if w == 0 || h == 0 || i.content != ct::SwashContent::Color { return None; } let data = i.data.chunks_exact(4).flat_map(|p| { let a = p[3] as u32; [(p[0] as u32 * a / 255) as u8, (p[1] as u32 * a / 255) as u8, (p[2] as u32 * a / 255) as u8, p[3]] }).collect(); Some((w, h, data, gx + i.placement.left as f32, gy - i.placement.top as f32, true)) })
            };
            if let Some((iw, ih, data, x0, y0, color)) = art { arts.push((iw, ih, data)); letters.push(Letter { x: x0 + iw as f32 * 0.5, y: y0 + ih as f32 * 0.5, hw: iw as f32 * 0.5, hh: ih as f32 * 0.5, uv: [0.0; 4], color, cx: mid.0, cy: mid.1, n, word, line }); }
        }
        // Side by side on one sheet, the tallest first.
        let area: u64 = arts.iter().map(|a| (a.0 + 1) as u64 * (a.1 + 1) as u64).sum();
        let aw = ((area as f64 * 1.15).sqrt().ceil() as u32).max(arts.iter().map(|a| a.0 + 1).max().unwrap_or(1)).clamp(1, 8192);
        let mut order: Vec<usize> = (0..arts.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(arts[*i].1));
        let (mut x, mut y, mut row) = (0, 0, 0);
        let mut places = vec![(0, 0); arts.len()];
        for i in order { let (w, h, _) = &arts[i]; if x + w + 1 > aw { x = 0; y += row; row = 0; } places[i] = (x, y); x += w + 1; row = row.max(h + 1); }
        let ah = (y + row).clamp(1, 8192);
        let atlas = g.texture(aw, ah, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        for (i, (w, h, d)) in arts.iter().enumerate() { let (x, y) = places[i]; if y + h > ah { continue; } g.fill_part(&atlas, x, y, *w, *h, d, w * 4); letters[i].uv = [x as f32 / aw as f32, y as f32 / ah as f32, (x + w) as f32 / aw as f32, (y + h) as f32 / ah as f32]; }
        let s = Rc::new(Sheet { count: [n, words.len() as u32, line], letters, lines, words, w: right.max(1.0), h: bottom.max(1.0), top: 0.0, tall: size, atlas, used: self.turn });
        if self.sheets.len() > 48 { let old = self.turn.saturating_sub(24); self.sheets.retain(|_, s| s.used > old); }
        self.sheets.insert(key, s.clone());
        s
    }
    /// The size of the block in pixels of a canvas of this height, and the room its edges and movements may need around it.
    pub fn measure(&mut self, g: &Gpu, t: &Text, px: f32, wide: f32) -> (f32, f32, f32) {
        let s = self.sheet(g, t, px, wide);
        let size = t.size * px;
        let moving = t.enter.is_some() || t.leave.is_some() || t.alive > 0 || t.spoken == Spoken::Grow;
        (s.w, s.h, (t.edge * size + t.shadow * size + t.shadow_blur * size * 1.5 + if t.back.is_some() { t.back_pad * size + 2.0 } else { 0.0 } + size * 0.3 + if moving { size * 1.4 } else { 0.0 }).ceil())
    }
    /// Whether it looks the same at every moment.
    pub fn still(t: &Text) -> bool { t.enter.is_none() && t.leave.is_none() && t.alive == 0 && (t.spoken == Spoken::None || t.words.is_empty()) }

    /// Draws the block into a picture with `pad` pixels around it. `at` counts from the start of the clip, which lasts `long`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, g: &Gpu, e: &mut wgpu::CommandEncoder, bind: &dyn Fn(&wgpu::Buffer, &wgpu::TextureView) -> wgpu::BindGroup, to: &wgpu::TextureView, tw: u32, th: u32, t: &Text, px: f32, wide: f32, pad: f32, at: T, long: T) {
        let s = self.sheet(g, t, px, wide);
        let size = t.size * px;
        let sec = outtake_core::secs(at) as f32;
        let mut quads: Vec<Quad> = Vec::with_capacity(s.letters.len() + s.lines.len());
        let now = if t.words.is_empty() { None } else { t.words.iter().rposition(|w| w.from <= at) };
        let alone = t.spoken == Spoken::Alone && now.is_some();
let all = whole(t, at, long);
        if let Some(c) = t.back {
            let p = t.back_pad * size;
            for (i, l) in s.lines.iter().enumerate() {
                if alone { continue; }
                let k = self::part(t, at, long, i as u32, s.count[2], By::Line).see;
                let (hw, hh) = (l.w * 0.5 + p, l.h * 0.5 + p * 0.35);
                quads.push(Quad { mid: [pad + l.x + l.w * 0.5, pad + l.y + l.h * 0.5, hw, hh], axes: [1.0, 0.0, 0.0, 1.0], uv: [t.back_round.min(1.0) * hh; 4], fill: c, fill2: c, edge: [0.0; 4], shade: [0.0; 4], more: [0.0, 1.0, 2.0, k] });
            }
        }
        if t.spoken == Spoken::Box && let Some((x0, x1, l)) = now.and_then(|n| s.words.get(n)) {
            let l = &s.lines[*l as usize];
            let p = size * 0.14;
            // The box slides from word to word.
            let (mut x0, mut x1) = (*x0, *x1);
            if let Some((px0, px1, pl)) = now.and_then(|n| n.checked_sub(1)).and_then(|n| s.words.get(n)) && s.lines[*pl as usize].y == l.y { let u = ((at - t.words[now.unwrap()].from) as f32 / 24_000.0).clamp(0.0, 1.0); let u = 1.0 - (1.0 - u).powi(3); x0 = px0 + (x0 - px0) * u; x1 = px1 + (x1 - px1) * u; }
            quads.push(Quad { mid: [pad + (x0 + x1) * 0.5, pad + l.y + l.h * 0.5, (x1 - x0) * 0.5 + p, l.h * 0.5], axes: [1.0, 0.0, 0.0, 1.0], uv: [size * 0.16; 4], fill: t.spoken_color, fill2: t.spoken_color, edge: [0.0; 4], shade: [0.0; 4], more: [0.0, 1.0, 2.0, all.see] });
        }
        let mid = (pad + s.w * 0.5, pad + s.h * 0.5);
        for l in &s.letters {
            let mut k = part(t, at, long, l.n, s.count[0], By::Letter).and(part(t, at, long, l.word, s.count[1], By::Word)).and(part(t, at, long, l.line, s.count[2], By::Line));
            let (mut fill, mut fill2) = (t.color, t.color2.unwrap_or(t.color));
            let i = l.n as f32;
            match t.alive { 1 => k.y += (sec * 5.0 - i * 0.55).sin() * 0.09 * t.size, 2 => k.turn += (sec * 6.0 + i * 1.7).sin() * 6.0, 3 => { let h = (i * 0.07 - sec * 0.35).rem_euclid(1.0); let c = hue(h); fill = [c[0], c[1], c[2], fill[3]]; fill2 = fill; } 4 => { let f = (sec * 18.0).floor(); let r = |a: f32| ((i * 12.9898 + f * 78.233 + a).sin() * 43758.547).fract(); k.x += r(0.0) * 0.05 * t.size; k.y += r(3.0) * 0.05 * t.size; } _ => {} }
            if let Some(n) = now {
                let w = l.word as usize;
                match t.spoken {
                    Spoken::Color => if w == n { fill = t.spoken_color; fill2 = fill; },
                    Spoken::Grow => if w == n { let u = ((at - t.words[n].from) as f32 / 28_800.0).clamp(0.0, 1.0); let g = 1.0 + 0.1 * outtake_core::Ease::Over.at(u); let c = s.words.get(n).map_or(l.cx, |w| (w.0 + w.1) * 0.5); k.w *= g; k.h *= g; k.x += (l.cx - c) * (g - 1.0) / px; fill = t.spoken_color; fill2 = fill; },
                    Spoken::Reveal => if w > n { k.see = 0.0; } else if w == n { let u = (at - t.words[n].from) as f32 / 24_000.0; k = k.and(moves::shift(Move::Up, u, true)); k.y *= 0.4; },
                    Spoken::Alone => if w != n { k.see = 0.0; } else if let Some(x) = s.words.get(n) { k.x += (s.w * 0.5 - (x.0 + x.1) * 0.5) / px; k.y += (s.h * 0.5 - (s.lines[x.2 as usize].y + s.lines[x.2 as usize].h * 0.5)) / px; let u = ((at - t.words[n].from) as f32 / 28_800.0).clamp(0.0, 1.0); let g = 0.7 + 0.3 * outtake_core::Ease::Over.at(u); k.w *= g; k.h *= g; k.x += (l.cx - (x.0 + x.1) * 0.5) * (g - 1.0) / px; },
                    _ => {}
                }
            } else if matches!(t.spoken, Spoken::Reveal | Spoken::Alone) && !t.words.is_empty() { k.see = 0.0; }
            if k.see <= 0.0 { continue; }
            let r = glam::Vec2::from_angle(k.turn.to_radians());
            let turn = |x: f32, y: f32| r.rotate(glam::vec2(x * k.w, y * k.h));
            // Around the middle of the letter, then the whole block around its own.
            let c = turn(l.x - l.cx, l.y - l.cy) + glam::vec2(pad + l.cx + k.x * px, pad + l.cy + k.y * px);
            let (ax, ay) = (turn(1.0, 0.0), turn(0.0, 1.0));
            let ra = glam::Vec2::from_angle(all.turn.to_radians());
            let big = |v: glam::Vec2| ra.rotate(v * glam::vec2(all.w, all.h));
            let c = big(c - glam::vec2(mid.0, mid.1)) + glam::vec2(mid.0 + all.x * px, mid.1 + all.y * px);
            let (ax, ay) = (big(ax), big(ay));
            let line = &s.lines[l.line as usize];
            let g = |y: f32| (y - line.y - line.h * 0.2) / (line.h * 0.65);
            quads.push(Quad { mid: [c.x, c.y, l.hw, l.hh], axes: [ax.x, ax.y, ay.x, ay.y], uv: l.uv, fill, fill2, edge: if t.edge > 0.0 { t.edge_color } else { [0.0; 4] }, shade: if t.shadow > 0.0 || t.shadow_blur > 0.0 { t.shadow_color } else { [0.0; 4] }, more: [g(l.y - l.hh), g(l.y + l.hh), l.color as u8 as f32, k.see] });
        }
        let _ = (s.top, s.tall);
        use wgpu::util::DeviceExt;
        let v = g.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&quads), usage: wgpu::BufferUsages::VERTEX });
        let atlas = s.atlas.create_view(&Default::default());
        let binds: Vec<_> = (0..4).map(|m| bind(&g.uniform(&Uni { size: [tw as f32, th as f32], off: [t.shadow * size * 0.7, t.shadow * size], mode: m as f32, pad: 0.0, atlas: [s.atlas.width() as f32, s.atlas.height() as f32] }), &atlas)).collect();
        let mut p = crate::comp::pass(e, to, true);
        if quads.is_empty() { return; }
        p.set_pipeline(self.pipe.as_ref().unwrap());
        p.set_vertex_buffer(0, v.slice(..));
        for (m, b) in binds.iter().enumerate() {
            if m == 1 && t.shadow <= 0.0 && t.shadow_blur <= 0.0 || m == 2 && t.edge <= 0.0 || m == 0 && t.back.is_none() && t.spoken != Spoken::Box { continue; }
            p.set_bind_group(0, b, &[]);
            p.draw(0..4, 0..quads.len() as u32);
        }
    }
    pub(crate) fn pipeline(g: &Gpu, layout: &wgpu::PipelineLayout) -> wgpu::RenderPipeline {
        let m = g.shader("text", &[include_str!("shaders/text.wgsl")]);
        let attrs: Vec<wgpu::VertexAttribute> = (0..8).map(|i| wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: i * 16, shader_location: i as u32 }).collect();
        g.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("text"), layout: Some(layout),
            vertex: wgpu::VertexState { module: &m, entry_point: Some("letter"), buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 128, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState { module: &m, entry_point: Some("ink"), targets: &[Some(wgpu::ColorTargetState { format: crate::gpu::CANVAS, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() }, depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        })
    }
}
impl Default for Texts { fn default() -> Self { Self::new() } }

/// How the block moves as one. How solid it is then counts for the finished picture and not here, since letters lie over each other's edges.
fn whole(t: &Text, at: T, long: T) -> Shift {
    let of = |m: &Option<(Move, By, T)>| m.filter(|m| m.1 == By::All);
    let a = of(&t.enter).map_or(Shift::STILL, |(m, _, l)| moves::shift(m, at as f32 / l.max(1) as f32, true));
    a.and(of(&t.leave).map_or(Shift::STILL, |(m, _, l)| moves::shift(m, (long - at) as f32 / l.max(1) as f32, false)))
}
pub fn seen(t: &Text, at: T, long: T) -> f32 { whole(t, at, long).see }
/// What letter, word or line number `i` of `n` does right now.
fn part(t: &Text, at: T, long: T, i: u32, n: u32, by: By) -> Shift {
    let mut s = Shift::STILL;
    let one = |m: Move, l: T, at: T, i: u32, coming: bool| {
        // All of them together take the given time; each takes a good part of it.
        let l = l.max(1) as f32;
        if m == Move::Type { return if at as f32 >= l * i as f32 / n.max(1) as f32 { Shift::STILL } else { Shift { see: 0.0, ..Shift::STILL } }; }
        let each = if n > 1 { l * 0.45 } else { l };
        let start = if n > 1 { (l - each) * i as f32 / (n - 1) as f32 } else { 0.0 };
        let mut k = moves::shift(m, (at as f32 - start) / each, coming);
        // One letter goes a short way, a whole clip a long one.
        (k.x, k.y) = (k.x * t.size * 2.2, k.y * t.size * 2.6);
        k
    };
    if let Some((m, b, l)) = t.enter && b == by { s = s.and(one(m, l, at, i, true)); }
    if let Some((m, b, l)) = t.leave && b == by { s = s.and(one(m, l, long - at, n.saturating_sub(1 + i), false)); }
    s
}
fn hue(h: f32) -> [f32; 3] { let k = |o: f32| (((h + o).fract() * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0) * 0.75 + 0.25; [k(0.0), k(2.0 / 3.0), k(1.0 / 3.0)] }
/// Three boxes one after the other look like a bell.
fn blurred(d: &mut [u8], w: usize, h: usize, sigma: f32) {
    let r = ((sigma * 1.88).round() as usize).max(1);
    let mut line = vec![0u8; w.max(h)];
    let mut run = |get: &mut dyn FnMut(usize) -> usize, n: usize, d: &mut [u8]| {
        for _ in 0..3 {
            for (i, l) in line[..n].iter_mut().enumerate() { *l = d[get(i)]; }
            let mut sum: u32 = line[..r.min(n)].iter().map(|x| *x as u32).sum();
            for i in 0..n { if i + r < n { sum += line[i + r] as u32; } if i > r { sum -= line[i - r - 1] as u32; } d[get(i)] = (sum / (2 * r as u32 + 1)) as u8; }
        }
    };
    for y in 0..h { run(&mut |x| y * w + x, w, d); }
    for x in 0..w { run(&mut |y| y * w + x, h, d); }
}
