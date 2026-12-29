//! Lays everything that is on the timeline at one moment over each other.
use crate::{gpu::{CANVAS, Gpu}, raster, text::Texts};
use outtake_core::{Blend, Clip, Cut, Fx, Id, Mask, MaskKind, Media, Project, SEC, T, What, moves::{self, Shift}, secs};
use outtake_ff::{Curve, Frame, Pixels};
use std::{collections::{HashMap,HashSet}, sync::Arc};

/// A picture on the card, ready to be laid somewhere.
pub struct Pic { pub a: wgpu::Texture, pub b: Option<wgpu::Texture>, pub kind: Kind, /// As it is shown, in its own pixels.
    pub w: f32, pub h: f32, pub turn: i32, pub full: bool, pub matrix: u16, pub curve: Curve }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Nv12, P010, Bare, Dressed }
impl Pic {
    /// Copies a picture from memory onto the card, into `old` if it has the same shape.
    pub fn load(g: &Gpu, f: &Frame, old: Option<Pic>, shown: (f32, f32), turn: i32) -> Pic {
        use wgpu::TextureFormat as F;
        let (w, h) = (f.w as u32, f.h as u32);
        let (kind, fa, fb) = match f.pixels { Pixels::Nv12 => (Kind::Nv12, F::R8Unorm, Some(F::Rg8Unorm)), Pixels::P010 if g.deep => (Kind::P010, F::R16Unorm, Some(F::Rg16Unorm)), Pixels::P010 => (Kind::Nv12, F::R8Unorm, Some(F::Rg8Unorm)), Pixels::Rgba => (Kind::Bare, F::Rgba8Unorm, None) };
        let mut p = match old {
            Some(o) if o.a.width() == w && o.a.height() == h && o.a.format() == fa && o.b.is_some() == fb.is_some() => o,
            _ => { let u = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST; Pic { a: g.texture(w, h, fa, u), b: fb.map(|f| g.texture(w.div_ceil(2), h.div_ceil(2), f, u)), kind, w: 0.0, h: 0.0, turn: 0, full: false, matrix: 709, curve: Curve::Sdr } }
        };
        (p.kind, p.w, p.h, p.turn, p.full, p.matrix, p.curve) = (kind, shown.0, shown.1, turn, f.full, f.matrix, f.curve);
        for n in 0..1 + fb.is_some() as usize {
            let (d, s) = f.plane(n);
            let t = if n == 0 { &p.a } else { p.b.as_ref().unwrap() };
            if f.pixels == Pixels::P010 && !g.deep {
                // The upper eight of ten bits.
                let wide = t.width() as usize * (n + 1);
                let v: Vec<u8> = (0..t.height() as usize).flat_map(|y| d[y * s..].chunks_exact(2).take(wide).map(|c| c[1])).collect();
                g.fill(t, &v, wide as u32);
            } else { g.fill(t, d, s as u32); }
        }
        p
    }
    pub fn image(g: &Gpu, i: &raster::Image) -> Pic { let a = g.texture(i.w, i.h, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST); g.fill(&a, &i.data, i.w * 4); Pic { a, b: None, kind: Kind::Dressed, w: i.shown.0, h: i.shown.1, turn: 0, full: true, matrix: 709, curve: Curve::Sdr } }
    pub fn bytes(&self) -> usize { let b = |t: &wgpu::Texture| (t.width() * t.height() * t.format().block_copy_size(None).unwrap_or(4)) as usize; b(&self.a) + self.b.as_ref().map_or(0, b) }
}
/// Where the pictures of films and images come from. None while one is still on its way.
pub trait Eyes {
    fn film(&mut self, c: &Clip, m: &Media, us: i64) -> Option<Arc<Pic>>;
    /// `long` is how many pixels its longer side is shown with.
    fn image(&mut self, m: &Media, long: f32) -> Option<Arc<Pic>>;
    fn cube(&mut self, path: &str) -> Option<Arc<wgpu::Texture>>;
    /// What was pressed around this time in a recording, newest last, with its age in seconds.
    fn keys(&mut self, _m: &Media, _us: i64) -> Vec<(String, f32)> { vec![] }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct U { size: [f32; 2], time: f32, seed: f32, scale: f32, k: f32, mode: f32, aspect: f32, p: [f32; 16] }
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct L { m0: [f32; 4], m1: [f32; 4], t: [f32; 4], crop: [f32; 4], size: [f32; 2], canvas: [f32; 2], see: f32, round: f32, kind: u32, flags: u32, matrix: u32, curve: u32, turn: u32, taps: u32 }

pub(crate) fn pass<'a>(e: &'a mut wgpu::CommandEncoder, to: &wgpu::TextureView, clear: bool) -> wgpu::RenderPass<'a> { pass_on(e, to, clear.then_some([0.0; 4])) }
fn pass_on<'a>(e: &'a mut wgpu::CommandEncoder, to: &wgpu::TextureView, clear: Option<[f64; 4]>) -> wgpu::RenderPass<'a> {
    e.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: clear.map_or(wgpu::LoadOp::Load, |[r, g, b, a]| wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a })), store: wgpu::StoreOp::Store } })], ..Default::default() })
}

pub struct Sheet { pub t: wgpu::Texture, pub v: wgpu::TextureView }
type Tex = Arc<Sheet>;

/// Where a clip lies: from pixels of the canvas back into the picture.
#[derive(Clone, Copy, Debug)]
pub struct Stand { m: glam::Mat2, t: glam::Vec2, pub see: f32, pub blur: f32, /// Its four corners on the canvas, in pixels.
    pub corners: [glam::Vec2; 4], pub size: glam::Vec2 }

pub struct Comp {
    pub g: Arc<Gpu>, bind: wgpu::BindGroupLayout, layout: wgpu::PipelineLayout, dummy: wgpu::TextureView, dummy3: wgpu::TextureView,
    m_place: wgpu::ShaderModule, m_comp: wgpu::ShaderModule, pipes: HashMap<(&'static str, wgpu::TextureFormat, bool), wgpu::RenderPipeline>, fx: HashMap<String, Option<(wgpu::RenderPipeline, Option<wgpu::RenderPipeline>)>>, own: HashMap<u64, Result<wgpu::RenderPipeline, String>>,
    pool: Vec<(Tex, u32)>, pub texts: Texts, shapes: HashMap<Id, (u64, Arc<Pic>)>, blocks: HashMap<Id, (u64, Arc<Pic>, f32)>, outlines: HashMap<Id, (u64, wgpu::TextureView)>, age: u32,
    pub offline:bool, used_shapes:HashSet<Id>,used_blocks:HashSet<Id>,used_masks:HashSet<Id>,
}
struct Now<'a> { p: &'a Project, t: T, w: u32, h: u32 }
impl Now<'_> { fn wide(&self) -> f32 { self.w as f32 / self.h as f32 } fn scale(&self) -> f32 { self.h as f32 / 1080.0 } }

fn section(all: &'static str, name: &str) -> Option<&'static str> { let k = format!("//! {name}\n"); let i = all.find(&k)? + k.len(); Some(&all[i..all[i..].find("\n//! ").map_or(all.len(), |j| i + j + 1)]) }
const BASE: &str = include_str!("shaders/base.wgsl");
const FX: &str = include_str!("shaders/fx.wgsl");
const CUTS: &str = include_str!("shaders/cuts.wgsl");
fn seen(c: &Clip) -> bool { c.on }

impl Comp {
    pub fn new(g: Arc<Gpu>) -> Comp {
        use wgpu::*;
        let tex = |binding, view_dimension| BindGroupLayoutEntry { binding, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false }, count: None };
        let sam = |binding| BindGroupLayoutEntry { binding, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None };
        let bind = g.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &[BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }, sam(1), sam(2), sam(3), tex(4, TextureViewDimension::D2), tex(5, TextureViewDimension::D2), tex(6, TextureViewDimension::D3)] });
        let layout = g.device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bind)], immediate_size: 0 });
        let dummy = g.texture(1, 1, TextureFormat::Rgba8Unorm, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST).create_view(&Default::default());
        let dummy3 = g.device.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: 2, height: 2, depth_or_array_layers: 2 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D3, format: TextureFormat::Rgba8Unorm, usage: TextureUsages::TEXTURE_BINDING, view_formats: &[] }).create_view(&Default::default());
        let m_place = g.shader("place", &[include_str!("shaders/place.wgsl")]);
        let m_comp = g.shader("comp", &[BASE, include_str!("shaders/comp.wgsl")]);
        let mut texts = Texts::new();
        texts.pipe = Some(Texts::pipeline(&g, &layout));
        Comp { bind, layout, dummy, dummy3, m_place, m_comp, pipes: HashMap::new(), fx: HashMap::new(), own: HashMap::new(), pool: vec![], texts, shapes: HashMap::new(), blocks: HashMap::new(), outlines: HashMap::new(), age:0,offline:false,used_shapes:HashSet::new(),used_blocks:HashSet::new(),used_masks:HashSet::new(),g }
    }
    fn sheet(&mut self, w: u32, h: u32) -> Tex {
        for (t, age) in &mut self.pool { if Arc::strong_count(t) == 1 && t.t.width() == w && t.t.height() == h { *age = self.age; return t.clone(); } }
        let t = self.g.texture(w, h, CANVAS, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let s = Arc::new(Sheet { v: t.create_view(&Default::default()), t });
        self.pool.push((s.clone(), self.age));
        s
    }
    fn pipe(&mut self, name: &'static str, format: wgpu::TextureFormat, over: bool) -> wgpu::RenderPipeline {
        let (g, l, a, b) = (&self.g, &self.layout, &self.m_place, &self.m_comp);
        self.pipes.entry((name, format, over)).or_insert_with(|| g.pass(l, if name == "place" { a } else { b }, name, format, over.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING))).clone()
    }
    fn group(&self, u: &wgpu::Buffer, a: &wgpu::TextureView, b: Option<&wgpu::TextureView>, cube: Option<&wgpu::TextureView>) -> wgpu::BindGroup {
        use wgpu::BindingResource::*;
        self.g.group(&self.bind, &[u.as_entire_binding(), Sampler(&self.g.linear), Sampler(&self.g.mirror), Sampler(&self.g.nearest), TextureView(a), TextureView(b.unwrap_or(&self.dummy)), TextureView(cube.unwrap_or(&self.dummy3))])
    }
    fn u(n: &Now, w: u32, h: u32) -> U { U { size: [w as f32, h as f32], time: (n.t as f64 / SEC as f64 % 3600.0) as f32, seed: 0.0, scale: n.scale(), k: 1.0, mode: 0.0, aspect: w as f32 / h as f32, p: [0.0; 16] } }
    #[allow(clippy::too_many_arguments)]
    fn run(&mut self, e: &mut wgpu::CommandEncoder, name: &'static str, u: U, a: &wgpu::TextureView, b: Option<&wgpu::TextureView>, to: &wgpu::TextureView, format: wgpu::TextureFormat, over: bool) {
        let p = self.pipe(name, format, over);
        let g = self.group(&self.g.uniform(&u), a, b, None);
        let mut r = pass_on(e, to, (!over).then_some([0.0; 4]));
        r.set_pipeline(&p);
        r.set_bind_group(0, &g, &[]);
        r.draw(0..3, 0..1);
    }

    /// Where a clip stands at a time counted from its start. `dims` is the size of its picture, laid into the canvas already.
    fn stand(&self, n: &Now, c: &Clip, t: T, dims: glam::Vec2) -> Stand {
        use glam::vec2;
        let l = &c.place;
        let mut s = Shift::STILL;
        if let Some((m, d)) = c.enter { s = s.and(moves::shift(m, t as f32 / d.max(1) as f32, true)); }
        if let Some((m, d)) = c.leave { s = s.and(moves::shift(m, (c.long - t) as f32 / d.max(1) as f32, false)); }
        for f in &c.fx { if f.on { s = s.and(moving(f, t, secs(t + c.at) as f32)); } }
        if let What::Text(x) = &c.what { s.see *= crate::text::seen(x, t, c.long); }
        let h = n.h as f32;
        let size = l.size.at(t);
        let k = vec2(size * l.w.at(t) * s.w, size * l.h.at(t) * s.h);
        let k = vec2(if k.x.abs() < 1e-4 { 1e-4 } else { k.x }, if k.y.abs() < 1e-4 { 1e-4 } else { k.y });
        let r = glam::Mat2::from_angle((l.turn.at(t) + s.turn).to_radians()) * glam::Mat2::from_diagonal(k);
        let a = vec2(l.ax.at(t), l.ay.at(t)) * dims;
        let at = vec2(n.w as f32 * 0.5, h * 0.5) + vec2(l.x.at(t) + s.x, l.y.at(t) + s.y) * h + a;
        // p = at + r (q - a), and q = (uv - 1/2) dims
        let inv = r.inverse();
        let m = glam::Mat2::from_diagonal(1.0 / dims) * inv;
        let t0 = (a - inv * at) / dims + 0.5;
        let corner = |x: f32, y: f32| at + r * (vec2(x, y) * dims - a);
        Stand { m, t: t0, see: (l.see.at(t) * s.see).clamp(0.0, 1.0), blur: s.blur * n.scale(), corners: [corner(-0.5, -0.5), corner(0.5, -0.5), corner(0.5, 0.5), corner(-0.5, 0.5)], size: dims * k }
    }
    /// The size of a clip's picture on the canvas before it is moved: as large as fits.
    pub fn dims(&mut self, p: &Project, c: &Clip, t: T, w: u32, h: u32) -> glam::Vec2 {
        let fit = |mw: f32, mh: f32| { let k = (w as f32 / mw.max(1.0)).min(h as f32 / mh.max(1.0)); glam::vec2(mw * k, mh * k) };
        match &c.what {
            What::Film { media } | What::Image { media } => p.media(*media).map_or(glam::vec2(w as f32, h as f32), |m| if m.w == 0 { glam::vec2(w as f32, h as f32) } else { fit(m.w as f32, m.h as f32) }),
            What::Text(x) => { let g = self.g.clone(); let (a, b, _) = self.texts.measure(&g, x, h as f32, w as f32 / h as f32); glam::vec2(a, b) }
            What::Shape(s) => glam::vec2(s.w.at(t).max(1e-3), s.h.at(t).max(1e-3)) * h as f32,
            _ => glam::vec2(w as f32, h as f32),
        }
    }
    /// The frame around a clip, for handles in the preview.
    pub fn frame(&mut self, p: &Project, c: &Clip, t: T, w: u32, h: u32) -> Stand { let l = (t - c.at).clamp(0, c.long); let d = self.dims(p, c, l, w, h); self.stand(&Now { p, t, w, h }, c, l, d) }

    #[allow(clippy::too_many_arguments)]
    fn place(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, c: &Clip, t: T, pic: &Pic, dims: glam::Vec2, grow: glam::Vec2, to: &wgpu::TextureView, clear: bool, see: f32) {
        // A picture with room around it is larger than what it stands for.
        let s0 = self.stand(n, c, t, dims);
        let fix = |s: &Stand| (glam::Mat2::from_diagonal(1.0 / grow) * s.m, (s.t - 0.5) / grow + 0.5);
        let (m0, t0) = fix(&s0);
        let (mut m1, mut t1, mut taps) = (m0, t0, 1);
        if c.smear > 0.0 {
            let d = (n.p.fps.one() as f32 * c.smear) as T;
            let a = self.stand(n, c, t - d / 2, dims);
            let b = self.stand(n, c, t + d / 2, dims);
            let far = a.corners.iter().zip(&b.corners).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
            if far > 1.0 { let x = fix(&a); let y = fix(&b); taps = (far * 0.5).ceil().clamp(2.0, 32.0) as u32; let l = L { m0: rows(x.0), m1: rows(y.0), t: [x.1.x, x.1.y, y.1.x, y.1.y], ..self.l(n, c, t, pic, grow, &s0, see, taps) }; return self.put(e, pic, l, to, clear, None); }
            (m1, t1) = (m0, t0);
        }
        let l = L { m0: rows(m0), m1: rows(m1), t: [t0.x, t0.y, t1.x, t1.y], ..self.l(n, c, t, pic, grow, &s0, see, taps) };
        // Only where it is.
        let (mut lo, mut hi) = (glam::Vec2::splat(f32::MAX), glam::Vec2::splat(f32::MIN));
        for (i, q) in s0.corners.iter().enumerate() { let o = s0.corners[(i + 2) % 4]; let m = (*q + o) * 0.5; let q = m + (*q - m) * grow.max_element(); lo = lo.min(q); hi = hi.max(q); }
        let whole = l.flags & 4 != 0;
        let lim = |v: f32, m: u32| v.clamp(0.0, m as f32) as u32;
        let (x0, y0, x1, y1) = if whole { (0, 0, n.w, n.h) } else { (lim(lo.x.floor() - 1.0, n.w), lim(lo.y.floor() - 1.0, n.h), lim(hi.x.ceil() + 1.0, n.w), lim(hi.y.ceil() + 1.0, n.h)) };
        self.put(e, pic, l, to, clear, Some([x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]));
    }
    #[allow(clippy::too_many_arguments)]
    fn l(&self, n: &Now, c: &Clip, t: T, pic: &Pic, grow: glam::Vec2, s: &Stand, see: f32, taps: u32) -> L {
        let p = &c.place;
        let edge = |a: &outtake_core::Anim| a.at(t).clamp(0.0, 1.0);
        let inner = |v: f32, g: f32| (v - 0.5) / g + 0.5;
        let (x0, x1, y0, y1) = (edge(&p.left), 1.0 - edge(&p.right), edge(&p.top), 1.0 - edge(&p.bottom));
        let bare = x0 <= 0.0 && x1 >= 1.0 && y0 <= 0.0 && y1 >= 1.0;
        let crop = if bare { [0.0, 0.0, 1.0, 1.0] } else { [inner(x0, grow.x), inner(y0, grow.y), inner(x1, grow.x).max(inner(x0, grow.x)), inner(y1, grow.y).max(inner(y0, grow.y))] };
        // A film that covers everything and is shaken must not show what is behind it.
        let shaken = c.fx.iter().any(|f| f.on && matches!(f.kind.as_str(), "shake" | "sway" | "pulse" | "jelly"));
        let fills = bare && matches!(c.what, What::Film { .. } | What::Image { .. } | What::Adjust) && shaken && s.size.x.abs() >= n.w as f32 * 0.85 && s.size.y.abs() >= n.h as f32 * 0.85 && p.x.at(t).abs() < 0.1 && p.y.at(t).abs() < 0.1;
        L { m0: [0.0; 4], m1: [0.0; 4], t: [0.0; 4], crop, size: [s.size.x.abs() * grow.x, s.size.y.abs() * grow.y], canvas: [n.w as f32, n.h as f32], see: s.see * see, round: p.round.at(t).clamp(0.0, 1.0), kind: match pic.kind { Kind::Nv12 => 0, Kind::P010 => 1, Kind::Bare => 2, Kind::Dressed => 3 }, flags: pic.full as u32 | (c.hard as u32) << 1 | (fills as u32) << 2, matrix: pic.matrix as u32, curve: match pic.curve { Curve::Sdr => 0, Curve::Pq => 1, Curve::Hlg => 2 }, turn: (pic.turn / 90) as u32, taps }
    }
    fn put(&mut self, e: &mut wgpu::CommandEncoder, pic: &Pic, l: L, to: &wgpu::TextureView, clear: bool, cut: Option<[u32; 4]>) {
        if l.see <= 0.0 || cut.is_some_and(|c| c[2] == 0 || c[3] == 0) { if clear { drop(pass(e, to, true)); } return; }
        let p = self.pipe("place", CANVAS, true);
        let a = pic.a.create_view(&Default::default());
        let b = pic.b.as_ref().map(|b| b.create_view(&Default::default()));
        let g = self.group(&self.g.uniform(&l), &a, b.as_ref(), None);
        let mut r = pass_on(e, to, clear.then_some([0.0; 4]));
        if let Some([x, y, w, h]) = cut { r.set_scissor_rect(x, y, w, h); }
        r.set_pipeline(&p);
        r.set_bind_group(0, &g, &[]);
        r.draw(0..3, 0..1);
    }

    /// The picture of a clip, its size on the canvas, and how much room lies around it.
    fn pic(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, c: &Clip, t: T, eyes: &mut dyn Eyes) -> Option<(Arc<Pic>, glam::Vec2, glam::Vec2)> {
        let one = glam::Vec2::ONE;
        match &c.what {
            What::Film { media } => { let m = n.p.media(*media)?; let q = eyes.film(c, m, c.source_us(t))?; let d = self.dims(n.p, c, t, n.w, n.h); Some((q, d, one)) }
            What::Image { media } => { let m = n.p.media(*media)?; let d = self.dims(n.p, c, t, n.w, n.h); let k = c.place.size.at(t) * c.place.w.at(t).max(c.place.h.at(t)); let q = eyes.image(m, d.max_element() * k)?; Some((q, d, one)) }
            What::Shape(s) => {
                let d = self.dims(n.p, c, t, n.w, n.h);
                let k = zoom(c, t);
                let key = { use std::hash::{Hash, Hasher}; let mut h = std::hash::DefaultHasher::new(); format!("{:?}", (s.figure, s.fill, s.fill2, s.edge, s.edge_color, s.round, d, k, n.h)).hash(&mut h); h.finish() };
                if self.offline{self.used_shapes.insert(c.id);}
                if self.shapes.get(&c.id).is_none_or(|x| x.0 != key) { let i = raster::shape(s, d.x / n.h as f32, d.y / n.h as f32, n.h as f32 * k)?; let mut p = Pic::image(&self.g, &i); (p.w, p.h) = (p.w / k, p.h / k); self.shapes.insert(c.id, (key, Arc::new(p))); }
                let p = self.shapes[&c.id].1.clone();
                let g = glam::vec2(p.w, p.h) / d;
                Some((p, d, g))
            }
            What::Text(x) => self.block(e, n, c, x, t),
            What::Keys { media, style } => {
                let m = n.p.media(*media)?;
                let keys = eyes.keys(m, c.source_us(t));
                if keys.is_empty() { return None; }
                let s = keys.iter().map(|k| k.0.as_str()).collect::<Vec<_>>().join("  ");
                let old = keys.last().map_or(0.0, |k| k.1);
                let dark = *style == 0;
                let x = outtake_core::Text { s, font: "Archivo Narrow".into(), size: 0.05, color: if dark { [1.0, 1.0, 1.0, 1.0] } else { [0.08, 0.08, 0.09, 1.0] }, back: Some(if dark { [0.05, 0.05, 0.06, 0.82] } else { [1.0, 1.0, 1.0, 0.92] }), back_pad: 0.35, back_round: 0.5, width: 0.9, ..Default::default() };
                let _ = old;
                self.block(e, n, c, &x, t)
            }
            _ => None,
        }
    }
    fn block(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, c: &Clip, x: &outtake_core::Text, t: T) -> Option<(Arc<Pic>, glam::Vec2, glam::Vec2)> {
        if x.s.trim().is_empty() { return None; }
        let g = self.g.clone();
        let (w, h, _) = self.texts.measure(&g, x, n.h as f32, n.wide());
        let d = glam::vec2(w, h);
        // Drawn as large as it is shown, so that growing letters stay sharp.
        let k = zoom(c, t).min(8192.0 / (w.max(h) * 1.6));
        let px = n.h as f32 * k;
        let (bw, bh, pad) = self.texts.measure(&g, x, px, n.wide());
        let (tw, th) = (((bw + pad * 2.0).ceil() as u32).clamp(1, 8192), ((bh + pad * 2.0).ceil() as u32).clamp(1, 8192));
        let still = Texts::still(x);
        let key = { use std::hash::{Hash, Hasher}; let mut h = std::hash::DefaultHasher::new(); format!("{x:?} {px} {}", if still { 0 } else { t }).hash(&mut h); h.finish() };
        let grow = glam::vec2(tw as f32, th as f32) / glam::vec2(bw, bh);
        if self.offline{self.used_blocks.insert(c.id);}
        if let Some((k0, p, _)) = self.blocks.get(&c.id) && *k0 == key { return Some((p.clone(), d, grow)); }
        let old = self.blocks.remove(&c.id).and_then(|b| Arc::try_unwrap(b.1).ok()).filter(|p| p.a.width() == tw && p.a.height() == th);
        let p = old.unwrap_or_else(|| Pic { a: g.texture(tw, th, CANVAS, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT), b: None, kind: Kind::Dressed, w: 0.0, h: 0.0, turn: 0, full: true, matrix: 709, curve: Curve::Sdr });
        let v = p.a.create_view(&Default::default());
        let (bind, dummy, dummy3) = (self.bind.clone(), self.dummy.clone(), self.dummy3.clone());
        let g2 = g.clone();
        let make = move |u: &wgpu::Buffer, a: &wgpu::TextureView| { use wgpu::BindingResource::*; g2.group(&bind, &[u.as_entire_binding(), Sampler(&g2.linear), Sampler(&g2.mirror), Sampler(&g2.nearest), TextureView(a), TextureView(&dummy), TextureView(&dummy3)]) };
        self.texts.draw(&g, e, &make, &v, tw, th, x, px, n.wide(), pad, t, c.long);
        let p = Arc::new(p);
        self.blocks.insert(c.id, (key, p.clone(), pad));
        Some((p, d, grow))
    }

    /// A soft copy, `sigma` pixels wide. It may be smaller than the original.
    fn soften(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, from: &Tex, sigma: f32) -> Tex {
        let (mut w, mut h, mut s) = (from.t.width(), from.t.height(), sigma);
        let mut now = from.clone();
        while s > 7.0 && w > 32 && h > 32 {
            (w, h, s) = (w.div_ceil(2), h.div_ceil(2), s * 0.5);
            let to = self.sheet(w, h);
            let u = Self::u(n, w, h);
            self.run(e, "down", u, &now.v, None, &to.v, CANVAS, false);
            now = to;
        }
        if s < 0.3 { return now; }
        for d in [[1.0 / w as f32, 0.0], [0.0, 1.0 / h as f32]] {
            let to = self.sheet(w, h);
            let mut u = Self::u(n, w, h);
            (u.p[0], u.p[1], u.p[2]) = (d[0], d[1], s);
            self.run(e, "bell", u, &now.v, None, &to.v, CANVAS, false);
            now = to;
        }
        now
    }
    /// One effect over a layer. `t` counts from the start of the clip.
    fn effect(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, f: &Fx, t: T, from: Tex, eyes: &mut dyn Eyes) -> Tex {
        if matches!(f.kind.as_str(), "shake" | "sway" | "pulse" | "jelly") { return from; }
        let mut u = Self::u(n, n.w, n.h);
        u.time = secs(t) as f32;
        u.seed = (f.id % 97) as f32;
        for (i, p) in f.p.iter().take(16).enumerate() { u.p[i] = p.at(t); }
        let cube = if f.kind == "lut" { match eyes.cube(&f.text) { Some(c) => Some(c.create_view(&Default::default())), None => return from } } else { None };
        let (main, pre) = if f.kind == "shader" {
            let Some(p) = self.own_shader(&f.text) else { return from };
            (p, None)
        } else {
            let (g, l) = (self.g.clone(), self.layout.clone());
            let Some(p) = self.fx.entry(f.kind.clone()).or_insert_with(|| {
                let s = section(FX, &f.kind)?;
                let m = g.shader(&f.kind, &[BASE, s, "\n@fragment fn main(@builtin(position) p: vec4f) -> @location(0) vec4f { return fx(p.xy / u.size); }\n", if s.contains("fn pre(") { "@fragment fn first(@builtin(position) p: vec4f) -> @location(0) vec4f { return pre(p.xy / u.size); }" } else { "" }]);
                Some((g.pass(&l, &m, "main", CANVAS, None), s.contains("fn pre(").then(|| g.pass(&l, &m, "first", CANVAS, None))))
            }).clone() else { return from };
            p
        };
        let sc = u.scale;
        let soft = match f.kind.as_str() { "blur" => Some(u.p[0] * 0.5), "tilt" => Some(u.p[0] * 0.4), "glow" => Some(u.p[1] * 0.5), "shadow" => Some(u.p[2] * 0.5), _ => None }.map(|s| s * sc);
        let aux = soft.map(|s| {
            let mut base = from.clone();
            if let Some(p) = pre { let to = self.sheet(n.w, n.h); self.draw(e, &p, u, &from.v, None, None, &to.v); base = to; }
            self.soften(e, n, &base, s)
        });
        let to = self.sheet(n.w, n.h);
        self.draw(e, &main, u, &from.v, aux.as_ref().map(|a| &a.v), cube.as_ref(), &to.v);
        to
    }
    #[allow(clippy::too_many_arguments)]
    fn draw(&self, e: &mut wgpu::CommandEncoder, p: &wgpu::RenderPipeline, u: U, a: &wgpu::TextureView, b: Option<&wgpu::TextureView>, cube: Option<&wgpu::TextureView>, to: &wgpu::TextureView) {
        let g = self.group(&self.g.uniform(&u), a, b, cube);
        let mut r = pass(e, to, true);
        r.set_pipeline(p);
        r.set_bind_group(0, &g, &[]);
        r.draw(0..3, 0..1);
    }
    fn own_shader(&mut self, code: &str) -> Option<wgpu::RenderPipeline> {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        code.hash(&mut h);
        let (g, l) = (self.g.clone(), self.layout.clone());
        self.own.entry(h.finish()).or_insert_with(|| crate::shader::build(&g, &l, BASE, code)).as_ref().ok().cloned()
    }
    /// What is wrong with somebody's own shader.
    pub fn shader_error(&mut self, code: &str) -> Option<String> { self.own_shader(code); use std::hash::{Hash, Hasher}; let mut h = std::hash::DefaultHasher::new(); code.hash(&mut h); self.own.get(&h.finish()).and_then(|r| r.as_ref().err().cloned()) }
    /// Several masks: everything that one of them shows is seen, then what is turned round is taken away.
    fn masks(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, c: &Clip, t: T, from: Tex) -> Tex {
        let mut l = from;
        let (away, show): (Vec<&Mask>, Vec<&Mask>) = c.masks.iter().partition(|m| m.not);
        if let [one] = show[..] { l = self.mask(e, n, c, one, t, l); }
        else if !show.is_empty() {
            let mut rest = l.clone();
            for m in show { let m = Mask { not: true, ..m.clone() }; rest = self.mask(e, n, c, &m, t, rest); }
            let to = self.sheet(n.w, n.h);
            self.run(e, "less", Self::u(n, n.w, n.h), &l.v, Some(&rest.v), &to.v, CANVAS, false);
            l = to;
        }
        for m in away { l = self.mask(e, n, c, m, t, l); }
        l
    }
    fn mask(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, c: &Clip, m: &Mask, t: T, from: Tex) -> Tex {
        let h = n.h as f32;
        let mut u = Self::u(n, n.w, n.h);
        let mut at = glam::vec2(m.x.at(t), m.y.at(t)) * h;
        let mut turn = m.turn.at(t).to_radians();
        let mut k = 1.0;
        if m.rides { let r = c.place.turn.at(t).to_radians(); k = c.place.size.at(t); at = glam::Vec2::from_angle(r).rotate(at * k) + glam::vec2(c.place.x.at(t), c.place.y.at(t)) * h; turn += r; }
        let mid = glam::vec2(n.w as f32 * 0.5, h * 0.5) + at;
        u.p[..9].copy_from_slice(&[mid.x, mid.y, m.w.at(t) * h * 0.5 * k, m.h.at(t) * h * 0.5 * k, turn, m.soft.at(t) * h * k, m.round.at(t), match m.kind { MaskKind::Box => 0.0, MaskKind::Oval => 1.0, MaskKind::Half => 2.0, MaskKind::Pen => 3.0 }, m.not as u8 as f32]);
        let mut pen = None;
        if m.kind == MaskKind::Pen {
            let r = glam::Vec2::from_angle(turn);
            let pts: Vec<[f32; 2]> = m.points.iter().map(|p| { let q = r.rotate(glam::vec2(p[0] * m.w.at(t), p[1] * m.h.at(t)) * k) + at / h; [q.x, q.y] }).collect();
            use std::hash::{Hash, Hasher};
            let mut hs = std::hash::DefaultHasher::new();
            (pts.iter().flatten().map(|f| f.to_bits()).collect::<Vec<_>>(), n.w, n.h).hash(&mut hs);
            let key = hs.finish();
            if self.offline{self.used_masks.insert(m.id);}
            if self.outlines.get(&m.id).is_none_or(|o| o.0 != key) { let Some(d) = raster::outline(&pts, n.w, n.h) else { return from }; let x = self.g.texture(n.w, n.h, wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST); self.g.fill(&x, &d, n.w); self.outlines.insert(m.id, (key, x.create_view(&Default::default()))); }
            pen = Some(self.outlines[&m.id].1.clone());
            u.p[5] = 0.0;
        }
        let to = self.sheet(n.w, n.h);
        self.run(e, "mask", u, &from.v, pen.as_ref(), &to.v, CANVAS, false);
        to
    }

    /// A clip alone on an empty canvas, with its effects and masks. None when there is nothing to see (yet).
    fn layer(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, c: &Clip, t: T, eyes: &mut dyn Eyes) -> Option<Tex> {
        let (pic, dims, grow) = self.pic(e, n, c, t, eyes)?;
        let to = self.sheet(n.w, n.h);
        self.place(e, n, c, t, &pic, dims, grow, &to.v, true, 1.0);
        Some(self.finish(e, n, c, t, to, eyes))
    }
    fn finish(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, c: &Clip, t: T, from: Tex, eyes: &mut dyn Eyes) -> Tex {
        let mut l = from;
        for f in &c.fx { if f.on { l = self.effect(e, n, f, t, l, eyes); } }
        l = self.masks(e, n, c, t, l);
        l
    }
    fn blur_of(c: &Clip, t: T) -> f32 { let mut b = 0.0; if let Some((m, d)) = c.enter { b += moves::shift(m, t as f32 / d.max(1) as f32, true).blur; } if let Some((m, d)) = c.leave { b += moves::shift(m, (c.long - t) as f32 / d.max(1) as f32, false).blur; } b }

    /// Everything at one moment. The picture stays valid until the next call.
    pub fn paint(&mut self, p: &Project, t: T, w: u32, h: u32, eyes: &mut dyn Eyes) -> Arc<Sheet> {
        self.age += 1;
        let text_mark=self.texts.frame_mark();
        if self.offline{self.used_shapes.clear();self.used_blocks.clear();self.used_masks.clear();}
        let age = self.age;
        self.pool.retain(|(x,a)|Arc::strong_count(x)>1||age-*a<if self.offline{3}else{90});
        let n = Now { p, t, w, h };
        let mut e = self.g.device.create_command_encoder(&Default::default());
        let mut base = self.sheet(w, h);
        drop(pass_on(&mut e, &base.v, Some([p.back[0] as f64, p.back[1] as f64, p.back[2] as f64, 1.0])));
        for track in p.pictures.iter() {
            if !p.plays(track) { continue; }
            // Which clip, or which two during a transition.
            let i = track.clips.partition_point(|c| c.at <= t);
            let mut now = (i > 0 && t < track.clips[i - 1].end()).then(|| i - 1);
            let mut both: Option<(usize, usize, &Cut, f32)> = None;
            let near = |k: usize| -> Option<(usize, usize, &Cut, f32)> { let b = track.clips.get(k)?; let c = b.cut.as_ref()?; let a = track.clips.get(k.checked_sub(1)?)?; if a.end() != b.at { return None; } let s = b.at - c.long / 2; (t >= s && t < s + c.long).then(|| (k - 1, k, c, (t - s) as f32 / c.long as f32)) };
            if let Some(k) = now { both = near(k).or_else(|| near(k + 1)); }
            if let Some((a, b, cut, k)) = both {
                let (a, b) = (&track.clips[a], &track.clips[b]);
                let blank = |me: &mut Self, e: &mut wgpu::CommandEncoder| { let s = me.sheet(w, h); drop(pass(e, &s.v, true)); s };
                let mut plain = |me: &mut Self, e: &mut wgpu::CommandEncoder, c: &Clip, coming: bool| { if !seen(c) { return blank(me, e); } let mut c = c.clone(); if coming { c.enter = None } else { c.leave = None } match me.layer(e, &n, &c, t - c.at, eyes) { Some(l) => l, None => blank(me, e) } };
                let la = plain(self, &mut e, a, false);
                let lb = plain(self, &mut e, b, true);
                if let Some(pipe) = self.cut(&cut.kind) {
                    let mut u = Self::u(&n, w, h);
                    (u.k, u.seed) = (k, (b.id % 31) as f32);
                    let d = outtake_core::fx::transition(&cut.kind).unwrap();
                    for (i, q) in d.params.iter().take(16).enumerate() { u.p[i] = cut.p.get(i).copied().unwrap_or(q.def); }
                    let to = self.sheet(w, h);
                    self.draw(&mut e, &pipe, u, &la.v, Some(&lb.v), None, &to.v);
                    base = self.over(&mut e, &n, to, base, if b.blend == a.blend { b.blend } else { Blend::Normal }, 1.0);
                }
                now = None;
            }
            let Some(k) = now else { continue };
            let c = &track.clips[k];
            if !seen(c) { continue; }
            let l = t - c.at;
            if matches!(c.what, What::Adjust) { base = self.adjust(&mut e, &n, c, l, base, eyes); continue; }
            let blur = Self::blur_of(c, l);
            let simple = c.blend == Blend::Normal && c.masks.is_empty() && blur < 0.3 && c.fx.iter().all(|f| !f.on || matches!(f.kind.as_str(), "shake" | "sway" | "pulse" | "jelly"));
            if simple { if let Some((pic, d, g)) = self.pic(&mut e, &n, c, l, eyes) { let to = base.clone(); self.place(&mut e, &n, c, l, &pic, d, g, &to.v, false, 1.0); } continue; }
            if let Some(mut x) = self.layer(&mut e, &n, c, l, eyes) {
                if blur >= 0.3 { x = self.soften(&mut e, &n, &x, blur * n.scale() * 0.5); }
                base = self.over(&mut e, &n, x, base, c.blend, 1.0);
            }
        }
        self.g.queue.submit([e.finish()]);
        // What belongs to clips that are gone.
        if self.offline{self.texts.trim_frame(text_mark);self.shapes.retain(|id,_|self.used_shapes.contains(id));self.blocks.retain(|id,_|self.used_blocks.contains(id));self.outlines.retain(|id,_|self.used_masks.contains(id));}else if self.age % 240 == 0 { let ids: std::collections::HashSet<Id> = p.clips().map(|c| c.id).collect(); self.shapes.retain(|k, _| ids.contains(k)); self.blocks.retain(|k, _| ids.contains(k)); let ms: std::collections::HashSet<Id> = p.clips().flat_map(|c| c.masks.iter().map(|m| m.id)).collect(); self.outlines.retain(|k, _| ms.contains(k)); }
        base
    }
    fn over(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, layer: Tex, base: Tex, b: Blend, k: f32) -> Tex {
        let mut u = Self::u(n, n.w, n.h);
        u.k = k;
        if b == Blend::Normal { self.run(e, "copy", u, &layer.v, None, &base.v, CANVAS, true); return base; }
        u.mode = Blend::ALL.iter().position(|x| *x == b).unwrap() as f32;
        let to = self.sheet(n.w, n.h);
        self.run(e, "blend", u, &layer.v, Some(&base.v), &to.v, CANVAS, false);
        to
    }
    /// Changes everything below: the picture so far becomes a film of its own for a moment.
    fn adjust(&mut self, e: &mut wgpu::CommandEncoder, n: &Now, c: &Clip, t: T, base: Tex, eyes: &mut dyn Eyes) -> Tex {
        let mut l = base.clone();
        let plain = c.place == outtake_core::Place { see: c.place.see.clone(), ..Default::default() } && c.enter.is_none() && c.leave.is_none() && !c.fx.iter().any(|f| f.on && matches!(f.kind.as_str(), "shake" | "sway" | "pulse" | "jelly"));
        if !plain {
            let pic = Pic { a: base.t.clone(), b: None, kind: Kind::Dressed, w: n.w as f32, h: n.h as f32, turn: 0, full: true, matrix: 709, curve: Curve::Sdr };
            let to = self.sheet(n.w, n.h);
            let see = self.stand(n, c, t, glam::vec2(n.w as f32, n.h as f32)).see;
            self.place(e, n, c, t, &pic, glam::vec2(n.w as f32, n.h as f32), glam::Vec2::ONE, &to.v, true, 1.0 / see.max(1e-3));
            l = to;
        }
        for f in &c.fx { if f.on { l = self.effect(e, n, f, t, l, eyes); } }
        let see = self.stand(n, c, t, glam::vec2(n.w as f32, n.h as f32)).see;
        if Arc::ptr_eq(&l, &base) { return base; }
        if c.masks.is_empty() {
            let to = self.sheet(n.w, n.h);
            let mut u = Self::u(n, n.w, n.h);
            u.k = see;
            self.run(e, "adjust", u, &l.v, Some(&base.v), &to.v, CANVAS, false);
            return to;
        }
        l = self.masks(e, n, c, t, l);
        self.over(e, n, l, base, c.blend, see)
    }
    fn cut(&mut self, kind: &str) -> Option<wgpu::RenderPipeline> {
        let (g, l) = (self.g.clone(), self.layout.clone());
        self.fx.entry(format!("cut {kind}")).or_insert_with(|| {
            let head = &CUTS[..CUTS.find("\n//! ").unwrap() + 1];
            let m = g.shader(kind, &[BASE, head, section(CUTS, kind)?, "\n@fragment fn main(@builtin(position) p: vec4f) -> @location(0) vec4f { return cut(p.xy / u.size); }"]);
            Some((g.pass(&l, &m, "main", CANVAS, None), None))
        }).as_ref().map(|p| p.0.clone())
    }

    /// Copies a finished picture to the screen's kind of texture.
    pub fn show(&mut self, from: &Sheet, to: &wgpu::TextureView, w: u32, h: u32, clear: bool) {
        let mut e = self.g.device.create_command_encoder(&Default::default());
        let u = U { size: [w as f32, h as f32], time: 0.0, seed: 0.0, scale: 1.0, k: 1.0, mode: 0.0, aspect: 1.0, p: [0.0; 16] };
        self.run(&mut e, if clear { "show_clear" } else { "show" }, u, &from.v, None, to, wgpu::TextureFormat::Rgba8Unorm, false);
        self.g.queue.submit([e.finish()]);
    }
    /// A finished picture as it goes into a film: brightness and colour apart.
    pub fn film(&mut self, e: &mut wgpu::CommandEncoder, from: &Sheet, y: &wgpu::TextureView, uv: &wgpu::TextureView, w: u32, h: u32, frame: i64) {
        let u = |w: u32, h: u32| U { size: [w as f32, h as f32], time: (frame % 977) as f32 / 60.0, seed: 0.0, scale: 1.0, k: 1.0, mode: 0.0, aspect: 1.0, p: [0.0; 16] };
        self.run(e, "luma_out", u(w, h), &from.v, None, y, wgpu::TextureFormat::R8Unorm, false);
        self.run(e, "chroma_out", u(w / 2, h / 2), &from.v, None, uv, wgpu::TextureFormat::Rg8Unorm, false);
    }
    /// Any picture alone, filling the texture: for thumbnails.
    pub fn alone(&mut self, pic: &Pic, w: u32, h: u32) -> Arc<Sheet> {
        let to = self.sheet(w, h);
        let mut e = self.g.device.create_command_encoder(&Default::default());
        let l = L { m0: [1.0 / w as f32, 0.0, 0.0, 1.0 / h as f32], m1: [0.0; 4], t: [0.0; 4], crop: [0.0, 0.0, 1.0, 1.0], size: [w as f32, h as f32], canvas: [w as f32, h as f32], see: 1.0, round: 0.0, kind: match pic.kind { Kind::Nv12 => 0, Kind::P010 => 1, Kind::Bare => 2, Kind::Dressed => 3 }, flags: pic.full as u32, matrix: pic.matrix as u32, curve: match pic.curve { Curve::Sdr => 0, Curve::Pq => 1, Curve::Hlg => 2 }, turn: (pic.turn / 90) as u32, taps: 1 };
        self.put(&mut e, pic, l, &to.v, true, None);
        self.g.queue.submit([e.finish()]);
        to
    }
}
fn rows(m: glam::Mat2) -> [f32; 4] { [m.x_axis.x, m.y_axis.x, m.x_axis.y, m.y_axis.y] }
/// How large something has to be drawn so that it is sharp, in steps, so that it isn't drawn anew for every picture.
fn zoom(c: &Clip, t: T) -> f32 {
    let p = &c.place;
    let k = p.size.keys.iter().map(|k| k.v).fold(p.size.at(t), f32::max) * p.w.at(t).abs().max(p.h.at(t).abs());
    if k <= 1.0 && !p.size.moves() { return k.clamp(0.05, 1.0); }
    2f32.powf((k.clamp(0.25, 8.0).log2() * 2.0).ceil() / 2.0)
}
/// The effects that move a clip instead of changing its picture.
fn moving(f: &Fx, t: T, now: f32) -> Shift {
    let v = |i: usize| f.p.get(i).map_or(0.0, |a| a.at(t));
    let s = Shift::STILL;
    let wave = |x: f32, seed: f32| { let i = x.floor(); let u = x - i; let h = |n: f32| { let v = (n * 127.1 + seed * 311.7 + f.id as f32 * 1.13).sin() * 43758.547; (v - v.floor()) * 2.0 - 1.0 }; let k = u * u * (3.0 - 2.0 * u); h(i) + (h(i + 1.0) - h(i)) * k };
    match f.kind.as_str() {
        "shake" => { let x = now * v(1); let q = if v(3) < 0.5 { x.floor() + (x - x.floor()) * v(3) * 2.0 } else { x }; Shift { x: wave(q, 1.0) * v(0) / 1080.0, y: wave(q, 2.0) * v(0) / 1080.0, turn: wave(q, 3.0) * v(2), ..s } }
        "sway" => { let x = now * v(1); let a = |s: f32| wave(x, s) * 0.7 + wave(x * 2.3, s + 5.0) * 0.3; Shift { x: a(1.0) * v(0) / 1080.0, y: a(2.0) * v(0) / 1080.0, turn: a(3.0) * v(0) * 0.04, ..s } }
        "pulse" => { let b = secs(t) as f32 * v(1) / 60.0; let k = 1.0 + v(0) * (-(b - b.floor()) * v(2)).exp(); Shift { w: k, h: k, ..s } }
        "jelly" => { let k = (now * v(1) * std::f32::consts::TAU * 0.5).sin() * v(0) * 0.3; Shift { w: 1.0 + k, h: 1.0 - k, ..s } }
        _ => s,
    }
}
