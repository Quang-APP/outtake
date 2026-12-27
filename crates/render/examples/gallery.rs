//! Contact sheets of all effects, transitions and ways to move letters:  gallery <picture> <cut-out picture> <out folder>
use outtake_core::*;
use outtake_render::*;

fn image(p: &mut Project, path: &str) -> Id {
    let i = outtake_ff::probe(std::path::Path::new(path)).unwrap().picture.unwrap();
    p.add_media(Media { id: 0, path: path.into(), near: String::new(), kind: MediaKind::Image, long: 0, w: i.w as u32, h: i.h as u32, turn: 0, fps: None, alpha: i.alpha, gop: 0, codec: i.codec, sounds: vec![], take: None })
}
struct Sheet { w: usize, h: usize, cols: usize, data: Vec<u8>, n: usize }
impl Sheet {
    fn new(w: usize, h: usize, cols: usize, n: usize) -> Sheet { Sheet { w, h, cols, data: vec![40; w * cols * h * n.div_ceil(cols) * 4], n: 0 } }
    fn add(&mut self, d: &[u8]) { let (x, y) = (self.n % self.cols * self.w, self.n / self.cols * self.h); let row = self.w * self.cols * 4; for j in 0..self.h { self.data[(y + j) * row + x * 4..][..self.w * 4].copy_from_slice(&d[j * self.w * 4..][..self.w * 4]); } self.n += 1; }
    fn save(self, p: &str) { let w = self.w * self.cols; let h = self.data.len() / w / 4; let f = std::fs::File::create(p).unwrap(); let mut e = png::Encoder::new(f, w as u32, h as u32); e.set_color(png::ColorType::Rgba); e.set_depth(png::BitDepth::Eight); e.write_header().unwrap().write_image_data(&self.data).unwrap(); }
}
struct Shop { g: std::sync::Arc<Gpu>, c: Comp, f: Feed, out: wgpu::Texture }
impl Shop {
    fn new(w: u32, h: u32) -> Shop { let g = Gpu::alone().unwrap(); let mut f = Feed::new(g.clone(), || {}); f.exact = true; Shop { c: Comp::new(g.clone()), out: g.texture(w, h, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC), f, g } }
    fn shot(&mut self, p: &Project, t: T) -> Vec<u8> { let (w, h) = (self.out.width(), self.out.height()); self.f.ready(p, t, 1.0, false); let s = self.c.paint(p, t, w, h, &mut self.f); self.c.show(&s, &self.out.create_view(&Default::default()), w, h, false); self.g.read(&self.out) }
}
fn label(p: &mut Project, s: &str) { let id = p.id(); let mut c = Clip::new(id, What::Text(std::sync::Arc::new(Text { s: s.into(), font: "Archivo Narrow".into(), size: 0.09, back: Some([0.0, 0.0, 0.0, 0.7]), back_pad: 0.2, back_round: 0.2, ..Default::default() })), 0, 60 * SEC); c.place.y = 0.42.into(); let t = p.add_track(false, 99); p.lay(c, Some(t)); }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h) = (480, 270);
    let mut s = Shop::new(w, h);
    let base = |cutout: bool| { let mut p = Project::new("x", 1920, 1080, Fps::new(60)); p.back = [0.16, 0.2, 0.26]; let m = image(&mut p, &a[1]); let c = image(&mut p, &a[2]); let i = p.add_file(if cutout { c } else { m }, 0, None, None)[0]; if !cutout { let m = p.media(m).unwrap(); let k = (1920.0 * m.h as f32) / (1080.0 * m.w as f32); p.clip_mut(i).unwrap().place.size = k.max(1.0 / k).into(); } (p, i) };
    let t0 = std::time::Instant::now();
    let all = fx::EFFECTS;
    let mut sheet = Sheet::new(w as usize, h as usize, 6, all.len());
    for d in all {
        let cut = matches!(d.id, "outline" | "shadow" | "jelly");
        let (mut p, i) = base(cut);
        let f = Fx::new(p.id(), d.id);
        p.clip_mut(i).unwrap().fx.push(f);
        label(&mut p, d.name);
        sheet.add(&s.shot(&p, SEC * 13 / 10));
    }
    sheet.save(&format!("{}/effects.png", a[3]));
    println!("effects {:?}", t0.elapsed());
    let mut sheet = Sheet::new(w as usize, h as usize, 6, fx::TRANSITIONS.len() * 3);
    for d in fx::TRANSITIONS {
        let (mut p, i) = base(false);
        p.clip_mut(i).unwrap().long = SEC;
        let track = p.track_of(i).unwrap().id;
        let id = p.id();
        let mut c = Clip::new(id, p.clip(i).unwrap().what.clone(), SEC, SEC);
        c.fx.push(Fx::new(9999, "duo"));
        c.place.size = 1.9.into();
        c.cut = Some(Cut { kind: d.id.into(), long: SEC, p: vec![] });
        p.lay(c, Some(track));
        label(&mut p, d.name);
        for k in [0.25, 0.5, 0.75] { sheet.add(&s.shot(&p, SEC / 2 + from_secs(k))); }
    }
    sheet.save(&format!("{}/cuts.png", a[3]));
    println!("cuts {:?}", t0.elapsed());
    let mut sheet = Sheet::new(w as usize, h as usize, 6, 60);
    let words = ["Xin chào, cả nhà!", "PRESS START", "Đứa nào đẩy tao?", "Oops…", "ĐỪNG NHẢY 😂", "nhặt cá đi"];
    for (n, (f, _)) in text::FONTS.iter().enumerate() {
        let (mut p, _) = base(false);
        let id = p.id();
        let mut t = Text { s: words[n % 6].into(), font: (*f).into(), size: 0.17, ..Default::default() };
        match n % 5 { 0 => { t.edge = 0.07; } 1 => { t.shadow = 0.06; t.color2 = Some([1.0, 0.45, 0.2, 1.0]); t.color = [1.0, 0.9, 0.3, 1.0]; } 2 => { t.back = Some([0.95, 0.3, 0.25, 1.0]); } 3 => { t.shadow_blur = 0.2; t.shadow = 0.03; } _ => { t.edge = 0.05; t.edge_color = [0.1, 0.1, 0.4, 1.0]; t.caps = true; } }
        p.lay(Clip::new(id, What::Text(t.into()), 0, 4 * SEC), None);
        label(&mut p, f);
        sheet.add(&s.shot(&p, SEC));
    }
    for m in moves::Move::CLIP.into_iter().chain([moves::Move::Type]) { for by in [moves::By::Letter, moves::By::All] { let (mut p, _) = base(false); let id = p.id(); let t = Text { s: "Bay vào đây".into(), size: 0.18, edge: 0.04, enter: Some((m, by, SEC)), ..Default::default() }; p.lay(Clip::new(id, What::Text(t.into()), 0, 4 * SEC), None); label(&mut p, m.name()); sheet.add(&s.shot(&p, SEC * 45 / 100)); } }
    for sp in [Spoken::Color, Spoken::Box, Spoken::Grow, Spoken::Reveal, Spoken::Alone] { let (mut p, _) = base(false); let id = p.id(); let ws = "Con bò này biết hát thật luôn á"; let t = Text { s: ws.into(), size: 0.13, edge: 0.05, width: 0.7, spoken: sp, words: ws.split(' ').enumerate().map(|(i, w)| Word { s: w.into(), from: i as T * SEC / 4, to: (i as T + 1) * SEC / 4 }).collect(), ..Default::default() }; p.lay(Clip::new(id, What::Text(t.into()), 0, 4 * SEC), None); label(&mut p, &format!("{sp:?}")); sheet.add(&s.shot(&p, SEC * 9 / 10)); }
    for f in Figure::ALL.into_iter().take(9) { let (mut p, _) = base(false); let id = p.id(); let mut x = Shape::new(f); x.edge = 0.014; let mut c = Clip::new(id, What::Shape(x), 0, 4 * SEC); c.place.turn = 8.0.into(); p.lay(c, None); label(&mut p, f.name()); sheet.add(&s.shot(&p, SEC)); }
    sheet.save(&format!("{}/words.png", a[3]));
    println!("words {:?}", t0.elapsed());
}
