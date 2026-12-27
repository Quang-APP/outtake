//! Films nobody would make: everything at once, at its limits and beyond. They must draw, and every point must be a colour.
use outtake_core::{moves::{By, Move}, *};
use outtake_render::*;
use std::sync::Arc;

struct Dice(u64);
impl Dice {
    fn n(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as usize % n }
    fn yes(&mut self, one_in: usize) -> bool { self.n(one_in) == 0 }
    /// Mostly within, now and then right at an end or far outside, as a typed number can be.
    fn f(&mut self, a: f32, b: f32) -> f32 { match self.n(12) { 0 => a, 1 => b, 2 => 0.0, 3 => b * 50.0, 4 => -b * 50.0, _ => a + (b - a) * self.n(1001) as f32 / 1000.0 } }
    fn anim(&mut self, a: f32, b: f32) -> Anim {
        let mut x = Anim::new(self.f(a, b));
        if self.yes(3) { for _ in 0..1 + self.n(4) { let (t, v) = (self.n(4_000_000) as T, self.f(a, b)); x.key(t, v); } let i = self.n(x.keys.len()); x.keys[i].ease = Ease::ALL[self.n(Ease::ALL.len())]; }
        x
    }
    fn color(&mut self) -> [f32; 4] { [self.f(0.0, 1.0), self.f(0.0, 1.0), self.f(0.0, 1.0), self.f(0.0, 1.0)] }
}
const MOVES: [Move; 16] = [Move::Fade, Move::Left, Move::Right, Move::Up, Move::Down, Move::Grow, Move::Shrink, Move::Pop, Move::Spin, Move::Drop, Move::Swing, Move::Slam, Move::Blur, Move::Roll, Move::Flicker, Move::Type];
const WORDS: [&str; 9] = ["Cá cắn câu!", "", " ", "\n\n", "A", "Nguyễn Thị Ấu Ẩm Ướt đi học lúc bảy giờ sáng mà vẫn trễ mất rồi", "😀👩‍👩‍👧", "日本語テキスト", "a\tb\r\nc \u{200b}\u{0301}"];

fn film(d: &mut Dice) -> Project {
    let (w, h) = [(1920, 1080), (1080, 1920), (16, 16), (3840, 200), (1080, 1080)][d.n(5)];
    let mut p = Project::new("wild", w, h, Fps::new(60));
    p.back = [d.f(0.0, 1.0), 0.2, 0.3];
    let mut at = [0; 4];
    for _ in 0..2 + d.n(7) {
        let what = match d.n(6) {
            0 => What::Adjust,
            1 | 2 => { let f = Figure::ALL[d.n(10)]; let mut s = Shape::new(f); s.w = d.anim(0.0, 2.0); s.h = d.anim(0.0, 2.0); s.edge = d.f(0.0, 0.1); s.round = d.f(0.0, 1.0); s.fill = d.color(); if d.yes(3) { s.fill2 = Some(d.color()); } What::Shape(s) }
            _ => {
                let s = WORDS[d.n(WORDS.len())].to_string();
                let mut t = Text { s: s.clone(), font: ["Baloo", "Playfair", "not there", ""][d.n(4)].into(), size: d.f(0.01, 0.6), color: d.color(), edge: d.f(0.0, 0.3), edge_color: d.color(), shadow: d.f(0.0, 0.3), shadow_color: d.color(), shadow_blur: d.f(0.0, 0.5), back_round: d.f(0.0, 1.0), back_pad: d.f(0.0, 1.0), gap: d.f(-0.2, 0.5), line: d.f(0.0, 2.0), width: d.f(0.0, 1.0), caps: d.yes(3), alive: d.n(7) as u8, spoken_color: d.color(), ..Default::default() };
                if d.yes(3) { t.back = Some(d.color()); }
                if d.yes(3) { t.color2 = Some(d.color()); }
                if d.yes(2) { t.enter = Some((MOVES[d.n(16)], [By::Letter, By::Word, By::Line, By::All][d.n(4)], d.n(3_000_000) as T)); }
                if d.yes(2) { t.leave = Some((MOVES[d.n(16)], [By::Letter, By::Word, By::Line, By::All][d.n(4)], d.n(3_000_000) as T)); }
                if d.yes(3) { t.spoken = [Spoken::None, Spoken::Color, Spoken::Box, Spoken::Grow, Spoken::Reveal, Spoken::Alone][d.n(6)]; let mut a = 0; for w in s.split_whitespace() { t.words.push(Word { s: w.into(), from: a, to: a + d.n(600_000) as T }); a += d.n(700_000) as T; } }
                What::Text(Arc::new(t))
            }
        };
        let row = d.n(4);
        while p.pictures.len() <= row { let n = p.pictures.len(); p.add_track(false, n); }
        let on = p.pictures[row].id;
        let id = p.id();
        let mut c = Clip::new(id, what, at[row], SHORTEST + d.n(2_500_000) as T);
        at[row] = c.end();
        c.place.x = d.anim(-1.0, 1.0); c.place.y = d.anim(-0.6, 0.6); c.place.size = d.anim(0.0, 3.0); c.place.w = d.anim(-1.0, 2.0); c.place.h = d.anim(-1.0, 2.0); c.place.turn = d.anim(-360.0, 360.0); c.place.see = d.anim(0.0, 1.0);
        c.place.left = d.anim(0.0, 1.0); c.place.right = d.anim(0.0, 1.0); c.place.top = d.anim(0.0, 1.0); c.place.round = d.anim(0.0, 1.0); c.place.ax = d.anim(-0.5, 0.5);
        c.blend = Blend::ALL[d.n(9)]; c.smear = d.f(0.0, 1.0); c.hard = d.yes(4);
        if d.yes(2) { c.enter = Some((MOVES[d.n(16)], d.n(3_000_000) as T)); }
        if d.yes(2) { c.leave = Some((MOVES[d.n(16)], d.n(3_000_000) as T)); }
        for _ in 0..d.n(4) {
            let e = &fx::EFFECTS[d.n(fx::EFFECTS.len())];
            let mut f = Fx::new(p.id(), e.id);
            for (v, q) in f.p.iter_mut().zip(e.params) { *v = d.anim(q.min, q.max); }
            c.fx.push(f);
        }
        for _ in 0..d.n(3) { let points = (0..d.n(40)).map(|_| [d.f(-1.0, 1.0), d.f(-0.5, 0.5)]).collect(); c.masks.push(Mask { id: p.id(), kind: [MaskKind::Box, MaskKind::Oval, MaskKind::Half, MaskKind::Pen][d.n(4)], x: d.anim(-1.0, 1.0), y: d.anim(-0.5, 0.5), w: d.anim(0.0, 2.0), h: d.anim(0.0, 1.0), turn: d.anim(-180.0, 180.0), soft: d.anim(0.0, 1.0), round: d.anim(0.0, 1.0), not: d.yes(2), points, rides: d.yes(2) }); }
        if d.yes(2) { let x = &fx::TRANSITIONS[d.n(fx::TRANSITIONS.len())]; c.cut = Some(Cut { kind: x.id.into(), long: d.n(1_000_000) as T, p: x.params.iter().map(|q| d.f(q.min, q.max)).collect() }); }
        p.lay(c, Some(on));
    }
    p.heal();
    p
}

#[test]
fn anything_draws() {
    let Ok(g) = Gpu::alone() else { eprintln!("no graphics here"); return };
    let (w, h) = (160, 90);
    let out = g.texture(w, h, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
    let (mut c, mut f) = (Comp::new(g.clone()), Feed::new(g.clone(), || {}));
    let films: u64 = std::env::var("WILD").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
    let from: u64 = std::env::var("WILD_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    for seed in from..from + films {
        let mut d = Dice(seed * 7919 + 13);
        let p = film(&mut d);
        let t0 = std::time::Instant::now();
        for _ in 0..4 {
            let t = d.n(p.end().max(1) as usize) as T;
            if std::env::var_os("WILD_SAY").is_some() { eprintln!("film {seed} at {t}"); }
            f.ready(&p, t, 1.0, false);
            let s = c.paint(&p, t, w, h, &mut f);
            c.show(&s, &out.create_view(&Default::default()), w, h, false);
        }
        assert_eq!(g.read(&out).len(), (w * h * 4) as usize);
        assert!(t0.elapsed().as_secs() < 20, "film {seed} took {:?}", t0.elapsed());
        // It also comes back from its file the same.
        let s = serde_json::to_string(&p).unwrap();
        let mut q: Project = serde_json::from_str(&s).unwrap_or_else(|e| panic!("film {seed}: {e}"));
        q.heal();
        let r = serde_json::to_string(&q).unwrap();
        let i = s.bytes().zip(r.bytes()).position(|(a, b)| a != b).unwrap_or(0).saturating_sub(60);
        assert!(s == r, "film {seed} is another one after saving:\n{}\n{}", String::from_utf8_lossy(&s.as_bytes()[i..(i + 160).min(s.len())]), String::from_utf8_lossy(&r.as_bytes()[i..(i + 160).min(r.len())]));
    }
}
