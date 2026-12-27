//! Small pictures: the strips on the timeline, the faces of projects, and the tiles that show what an effect does by doing it.
use super::*;
use crate::shell::Stage;
use outtake_engine::strips::{self, Spot as Place, Strips};
use outtake_render::{Eyes, Pic, raster, wgpu as w};
use std::{collections::BTreeMap, sync::Arc};

const COLS: usize = 12;
const ROWS: usize = 20;
/// One large sheet for all small pictures. What hasn't been looked at for longest makes room.
#[derive(Default)]
pub struct Atlas { tex: Option<egui::TextureHandle>, map: HashMap<Id, BTreeMap<i64, usize>>, slots: Vec<(Option<Place>, u64, [f32; 2])>, turn: u64 }
impl Atlas {
    fn put(&mut self, ctx: &egui::Context, at: Place, s: strips::Small) {
        let tex = self.tex.get_or_insert_with(|| ctx.load_texture("strips", egui::ColorImage::filled([COLS * strips::W, ROWS * strips::H], egui::Color32::TRANSPARENT), egui::TextureOptions::LINEAR)).clone();
        if self.slots.is_empty() { self.slots = vec![(None, 0, [0.0; 2]); COLS * ROWS]; }
        let n = self.map.get(&at.media).and_then(|m| m.get(&at.at)).copied().unwrap_or_else(|| self.slots.iter().enumerate().min_by_key(|s| (s.1.0.is_some(), s.1.1)).unwrap().0);
        if let Some(old) = self.slots[n].0.take() && let Some(m) = self.map.get_mut(&old.media) { m.remove(&old.at); }
        self.slots[n] = (Some(at), self.turn, [s.w as f32, s.h as f32]);
        self.map.entry(at.media).or_default().insert(at.at, n);
        tex.clone().set_partial([n % COLS * strips::W, n / COLS * strips::H], egui::ColorImage::from_rgba_unmultiplied([s.w, s.h], &s.rgba), egui::TextureOptions::LINEAR);
    }
    fn look(&mut self, n: usize) -> (egui::TextureId, Rect) {
        self.slots[n].1 = self.turn;
        let s = self.slots[n].2;
        let (x, y, w, h) = ((n % COLS * strips::W) as f32, (n / COLS * strips::H) as f32, (COLS * strips::W) as f32, (ROWS * strips::H) as f32);
        // Half a pixel in, so that the neighbour doesn't shine through.
        (self.tex.as_ref().unwrap().id(), Rect::from_min_max(pos2((x + 0.5) / w, (y + 0.5) / h), pos2((x + s[0] - 0.5) / w, (y + s[1] - 0.5) / h)))
    }
    pub fn has(&self, at: Place) -> bool { self.map.get(&at.media).is_some_and(|m| m.contains_key(&at.at)) }
    /// This picture, or the nearest one there is.
    pub fn get(&mut self, at: Place) -> Option<(egui::TextureId, Rect)> {
        let m = self.map.get(&at.media)?;
        let n = m.get(&at.at).copied().or_else(|| { let a = m.range(..at.at).next_back(); let b = m.range(at.at..).next(); match (a, b) { (Some(a), Some(b)) => Some(if at.at - a.0 <= b.0 - at.at { *a.1 } else { *b.1 }), (a, b) => a.or(b).map(|x| *x.1) } })?;
        Some(self.look(n))
    }
    pub fn forget(&mut self, media: Id) { if let Some(m) = self.map.remove(&media) { for n in m.into_values() { self.slots[n] = (None, 0, [0.0; 2]); } } }
}

/// Stands in for the films of a project while a tile is painted.
struct Easel { pics: [Arc<Pic>; 3] }
const SEA: Id = 1;
const CAMP: Id = 2;
const HERO: Id = 3;
impl Eyes for Easel {
    fn film(&mut self, _: &Clip, m: &Media, _: i64) -> Option<Arc<Pic>> { self.pics.get(m.id as usize - 1).cloned() }
    fn image(&mut self, m: &Media, _: f32) -> Option<Arc<Pic>> { self.pics.get(m.id as usize - 1).cloned() }
    fn cube(&mut self, _: &str) -> Option<Arc<w::Texture>> { None }
}
struct Cell { tex: w::Texture, id: egui::TextureId, made: bool, moved: bool }
#[derive(Default)]
pub struct Tiles { pub strip: Atlas, pub faces: HashMap<PathBuf, Option<egui::TextureHandle>>, easel: Option<Easel>, cells: HashMap<String, Cell>, left: u32 }
pub const TW: u32 = 200;
pub const TH: u32 = 112;
/// The wide one on the first screen.
pub const WW: u32 = 1056;
pub const WH: u32 = 264;
impl Tiles {
    pub fn begin(&mut self, ctx: &egui::Context, s: &mut Strips) {
        self.left = 3;
        self.strip.turn += 1;
        for (at, p) in s.take() { if let Some(p) = p { self.strip.put(ctx, at, p); } }
    }
    pub fn face(&mut self, ctx: &egui::Context, p: &Path) -> Option<egui::TextureHandle> {
        self.faces.entry(p.into()).or_insert_with(|| { let (w, h, d) = crate::shell::png(&std::fs::read(p).ok()?)?; Some(ctx.load_texture("face", egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &d), egui::TextureOptions::LINEAR)) }).clone()
    }
    /// The picture of a tile. It is painted once when it is first seen, and again and again while the pointer rests on it.
    pub fn show(&mut self, st: &Stage, comp: &mut Comp, ctx: &egui::Context, name: &str, hot: Option<f64>, still: f64, make: impl FnOnce(&mut Project)) -> Option<egui::TextureId> { self.any(st, comp, ctx, name, hot, still, [TW, TH], make) }
    pub fn wide(&mut self, st: &Stage, comp: &mut Comp, ctx: &egui::Context, name: &str, hot: Option<f64>, still: f64, make: impl FnOnce(&mut Project)) -> Option<egui::TextureId> { self.any(st, comp, ctx, name, hot, still, [WW, WH], make) }
    #[allow(clippy::too_many_arguments)]
    fn any(&mut self, st: &Stage, comp: &mut Comp, ctx: &egui::Context, name: &str, hot: Option<f64>, still: f64, [tw, th]: [u32; 2], make: impl FnOnce(&mut Project)) -> Option<egui::TextureId> {
        let cell = self.cells.get(name);
        let need = cell.is_none_or(|c| !c.made || c.moved && hot.is_none()) || hot.is_some();
        if need && (self.left > 0 || hot.is_some()) {
            self.left = self.left.saturating_sub(1);
            let g = st.gpu.clone();
            let easel = self.easel.get_or_insert_with(|| { let p = |d: &[u8], s: f32| Arc::new(Pic::image(&g, &raster::vector(d, s).unwrap())); Easel { pics: [p(include_bytes!("../../../assets/art/sea.svg"), 480.0), p(include_bytes!("../../../assets/art/camp.svg"), 480.0), p(include_bytes!("../../../assets/art/hero.svg"), 270.0)] } });
            let mut p = Project::new("", 1080 * tw / th, 1080, Fps::new(60));
            for (id, w, h) in [(SEA, 1920, 1080), (CAMP, 1920, 1080), (HERO, 960, 1080)] { p.media.push(Arc::new(Media { id, path: String::new(), near: String::new(), kind: MediaKind::Image, long: 0, w, h, turn: 0, fps: None, alpha: id == HERO, gop: 0, codec: String::new(), sounds: vec![], take: None })); }
            // Far away from the numbers of real clips.
            p.next = (1 << 40) + key(name) % (1 << 40);
            make(&mut p);
            let c = self.cells.entry(name.into()).or_insert_with(|| { let tex = st.gpu.texture(tw, th, w::TextureFormat::Rgba8Unorm, w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING); let id = st.show(&tex); Cell { tex, id, made: false, moved: false } });
            let s = comp.paint(&p, from_secs(hot.unwrap_or(still)), tw, th, easel);
            comp.show(&s, &c.tex.create_view(&Default::default()), tw, th, false);
            (c.made, c.moved) = (true, hot.is_some());
            if hot.is_some() { ctx.request_repaint(); }
        } else if need { ctx.request_repaint(); }
        self.cells.get(name).filter(|c| c.made).map(|c| c.id)
    }
}
pub fn sea(p: &mut Project, at: T, long: T) -> Id { still(p, SEA, at, long) }
pub fn camp(p: &mut Project, at: T, long: T) -> Id { still(p, CAMP, at, long) }
pub fn hero(p: &mut Project, at: T, long: T) -> Id { still(p, HERO, at, long) }
fn still(p: &mut Project, media: Id, at: T, long: T) -> Id { let id = p.id(); p.lay(Clip::new(id, What::Image { media }, at, long), None); id }
