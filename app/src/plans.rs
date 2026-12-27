//! Films that are finished but for the pictures: numbered places wait for the clips.
use crate::i18n::tr;
use outtake_core::{moves::{By, Move}, *};
use outtake_engine::{import, store, tools};
use std::{path::PathBuf, sync::Arc};

pub struct Plan { pub name: &'static str, pub about: &'static str, pub tall: bool, make: fn(&mut Desk) -> Option<()> }
pub const ALL: [Plan; 4] = [
    Plan { name: "Steam trailer", about: "30 seconds, six clips", tall: false, make: trailer },
    Plan { name: "Devlog short", about: "15 seconds, four clips", tall: true, make: short },
    Plan { name: "Before and after", about: "10 seconds, two clips", tall: true, make: change },
    Plan { name: "Steam page clip", about: "9 seconds in a loop, no sound", tall: false, make: page },
];
const K: [f32; 4] = [0.05, 0.05, 0.06, 1.0];
const Y: [f32; 4] = [1.0, 0.84, 0.16, 1.0];

struct Desk { p: Project, holes: usize, names: Vec<Id> }
fn s(x: f64) -> T { from_secs(x) }
fn grow(a: f32, b: f32, long: f64) -> Anim { let mut m = Anim::new(a); m.keys = vec![Key { t: 0, v: a, ease: Ease::Soft }, Key { t: s(long), v: b, ease: Ease::Soft }]; m }
/// The picture that keeps a place free. A drawing, so it is sharp in every size.
fn hole(n: usize, tall: bool) -> Option<PathBuf> {
    let (w, h) = if tall { (1080, 1920) } else { (1920, 1080) };
    let c = ["#2b4b4b", "#4a3b2a", "#43304a", "#2c3c55", "#3c472b", "#4d2f2c"][(n - 1) % 6];
    let (x, y) = (w / 2, h / 2);
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"{c}\"/><rect x=\"60\" y=\"60\" width=\"{}\" height=\"{}\" rx=\"36\" fill=\"none\" stroke=\"#ffffff\" stroke-opacity=\"0.35\" stroke-width=\"6\" stroke-dasharray=\"34 24\"/>{}</svg>", w - 120, h - 120, dots(n, x, y));
    let d = store::data().join("holes");
    let f = d.join(format!("hole-{n}{}.svg", if tall { "-tall" } else { "" }));
    if std::fs::read_to_string(&f).ok().as_deref() != Some(svg.as_str()) { std::fs::create_dir_all(&d).ok()?; std::fs::write(&f, svg).ok()?; }
    Some(f)
}
/// The number as dots like on a die, with the sign for a film above. Letters in a drawing would hang on the fonts of the machine.
fn dots(n: usize, x: i32, y: i32) -> String {
    let mut o = format!("<path d=\"M{} {}l120 70l-120 70z\" fill=\"#ffffff\" fill-opacity=\"0.85\"/>", x - 40, y - 130);
    for i in 0..n as i32 { o += &format!("<circle cx=\"{}\" cy=\"{}\" r=\"15\" fill=\"#ffffff\" fill-opacity=\"0.85\"/>", x + i * 54 - (n as i32 - 1) * 27, y + 90); }
    o
}
impl Desk {
    fn hole(&mut self, at: f64, long: f64, from: f32, to: f32) -> Option<Id> {
        self.holes += 1;
        let m = import::look(&hole(self.holes, self.p.h > self.p.w)?).ok()?;
        let media = self.p.add_media(m);
        let id = self.p.id();
        let mut c = Clip::new(id, What::Image { media }, s(at), s(long));
        c.place.size = grow(from, to, long);
        c.name = format!("{} {}", tr("Your clip"), self.holes);
        let on = self.p.pictures[0].id;
        self.p.lay(c, Some(on));
        self.names.push(id);
        Some(id)
    }
    fn cut(&mut self, id: Id, kind: &str, long: f64) { if let Some(c) = self.p.clip_mut(id) { c.cut = Some(Cut { kind: kind.into(), long: s(long), p: vec![] }); } }
    fn words(&mut self, at: f64, long: f64, x: f32, y: f32, t: Text) -> Id {
        let id = self.p.id();
        let mut c = Clip::new(id, What::Text(Arc::new(t)), s(at), s(long));
        (c.place.x, c.place.y) = (x.into(), y.into());
        let on = self.p.pictures[1].id;
        self.p.lay(c, Some(on));
        id
    }
    fn sound(&mut self, id: &str, at: f64, db: f32) -> Option<()> {
        let media = self.p.add_media(import::look(&crate::edit::library::made_file(id)?).ok()?);
        while self.p.sounds.len() < 2 { self.p.add_track(true, usize::MAX); }
        let on = self.p.sounds[1].id;
        for i in self.p.add_file(media, s(at), Some(on), None) { self.p.clip_mut(i)?.tone.gain = db.into(); }
        Some(())
    }
    /// Music for so long, from its beginning again when it runs out.
    fn music(&mut self, id: &str, from: f64, to: f64, db: f32) -> Option<()> {
        let media = self.p.add_media(import::look(&crate::edit::library::made_file(id)?).ok()?);
        let long = self.p.media(media)?.long;
        let on = self.p.sounds[0].id;
        self.p.track_mut(on)?.name = tr("Music").into();
        let mut at = s(from);
        while at < s(to) {
            for i in self.p.add_file(media, at, Some(on), None) { let c = self.p.clip_mut(i)?; c.tone.gain = db.into(); c.long = c.long.min(s(to) - at); if at + long >= s(to) { c.tone.fall = s(1.0); } }
            at += long;
        }
        Some(())
    }
}
pub fn make(n: usize) -> Option<Project> {
    let plan = &ALL[n];
    let (w, h) = if plan.tall { (1080, 1920) } else { (1920, 1080) };
    let mut d = Desk { p: Project::new(tr(plan.name), w, h, Fps::new(60)), holes: 0, names: vec![] };
    while d.p.pictures.len() < 2 { d.p.add_track(false, usize::MAX); }
    (plan.make)(&mut d)?;
    d.p.tidy();
    Some(d.p)
}
fn t(k: &'static str, font: &str, size: f32) -> Text { Text { s: tr(k).into(), font: font.into(), size, width: 0.86, ..Default::default() } }
fn big(k: &'static str) -> Text { Text { edge: 0.07, edge_color: K, caps: true, enter: Some((Move::Slam, By::Word, s(0.28))), leave: Some((Move::Fade, By::All, s(0.2))), ..t(k, "Anton", 0.15) } }

/// Slow for eight seconds, then faster and faster, then the name.
fn trailer(d: &mut Desk) -> Option<()> {
    d.hole(0.0, 4.0, 1.05, 1.16)?;
    let b = d.hole(4.0, 4.0, 1.16, 1.05)?;
    d.cut(b, "dip", 0.8);
    d.words(1.0, 2.6, 0.0, 0.0, Text { shadow_blur: 0.16, shadow_color: [0.0, 0.0, 0.0, 0.7], enter: Some((Move::Blur, By::Word, s(0.7))), leave: Some((Move::Fade, By::All, s(0.4))), ..t("One small line about your world", "Playfair", 0.085) });
    let mut last = 0;
    for (i, (at, long)) in [(8.0, 4.0), (12.0, 4.0), (16.0, 3.0), (19.0, 3.0)].into_iter().enumerate() {
        let c = d.hole(at, long, 1.12, 1.0)?;
        d.cut(c, if i == 0 { "flashcut" } else { "whip" }, if i == 0 { 0.24 } else { 0.4 });
        last = c;
    }
    let _ = last;
    for (at, w) in [(9.0, "Fight"), (13.0, "Build"), (17.0, "Survive")] { d.words(at, 1.7, 0.0, 0.3, big(w)); }
    // The end card stands on the first clip once more, out of focus.
    let first = d.names[0];
    let mut e = (**d.p.clip(first)?).clone();
    (e.id, e.at, e.long) = (d.p.id(), s(22.0), s(8.0));
    e.place.size = grow(1.2, 1.32, 8.0);
    let (n, m) = (d.p.id(), d.p.id());
    let (mut blur, mut dark) = (Fx::new(n, "blur"), Fx::new(m, "color"));
    blur.p[0] = 24.0.into();
    dark.p[0] = (-0.25).into();
    e.fx = vec![blur, dark];
    let (id, on) = (e.id, d.p.pictures[0].id);
    d.p.lay(e, Some(on));
    d.cut(id, "zoom", 0.5);
    let a = d.words(22.4, 7.2, 0.0, -0.1, Text { edge: 0.05, edge_color: K, enter: Some((Move::Slam, By::All, s(0.35))), ..t("YOUR GAME", "Dela Gothic", 0.2) });
    let _ = a;
    let id = d.p.id();
    let mut c = Clip::new(id, What::Text(Arc::new(Text { color: K, back: Some(Y), back_round: 0.25, back_pad: 0.4, enter: Some((Move::Up, By::All, s(0.4))), ..t("Wishlist now on Steam", "Montserrat", 0.065) })), s(23.6), s(6.0));
    c.place.y = 0.18.into();
    d.p.lay(c, None);
    d.music("storm", 0.0, 8.0, -9.0)?;
    d.music("run", 8.0, 30.0, -8.0)?;
    for (x, at, db) in [("riser", 6.0, -10.0), ("slam", 8.0, -4.0), ("swish", 11.8, -9.0), ("swish", 15.8, -9.0), ("swish", 18.8, -9.0), ("riser", 20.0, -11.0), ("boom", 22.4, -3.0)] { d.sound(x, at, db)?; }
    d.p.marks = [(8.0, "It begins"), (22.0, "The name")].map(|(t, n)| Mark { t: s(t), name: tr(n).into(), color: 0 }).to_vec();
    Some(())
}
/// A question first, because nobody waits.
fn short(d: &mut Desk) -> Option<()> {
    let cap = |k: &'static str| Text { edge: 0.1, edge_color: K, enter: Some((Move::Pop, By::Word, s(0.25))), ..t(k, "Montserrat", 0.052) };
    d.hole(0.0, 2.5, 1.12, 1.0)?;
    for (at, long, k) in [(2.5, 4.0, "slide"), (6.5, 4.0, "whip"), (10.5, 4.5, "zoom")] { let c = d.hole(at, long, 1.0, 1.08)?; d.cut(c, k, 0.35); }
    d.words(0.0, 2.4, 0.0, -0.26, Text { color: K, back: Some(Y), back_round: 0.2, back_pad: 0.3, enter: Some((Move::Pop, By::All, s(0.2))), ..t("I gave my enemies a brain", "Archivo Black", 0.05) });
    for (at, long, k) in [(2.7, 3.6, "First they just stood there"), (6.7, 3.6, "Then they learned to hide"), (10.7, 2.3, "Now I can't beat my own game")] { d.words(at, long, 0.0, 0.22, cap(k)); }
    d.words(13.1, 1.9, 0.0, -0.05, Text { edge: 0.08, edge_color: K, color: Y, enter: Some((Move::Slam, By::All, s(0.25))), ..t("Follow for part 2", "Anton", 0.085) });
    d.music("run", 0.0, 15.0, -10.0)?;
    for (x, at, db) in [("pop", 0.0, -6.0), ("swish", 2.3, -8.0), ("swish", 6.3, -8.0), ("whoosh", 10.2, -8.0), ("hit", 13.1, -5.0)] { d.sound(x, at, db)?; }
    Some(())
}
fn change(d: &mut Desk) -> Option<()> {
    let a = d.hole(0.0, 10.0, 1.0, 1.06)?;
    let b = d.hole(10.0, 10.0, 1.0, 1.06)?;
    tools::compare(&mut d.p, a, b, [tr("Before"), tr("After")])?;
    let id = d.p.id();
    let mut c = Clip::new(id, What::Text(Arc::new(Text { edge: 0.08, edge_color: K, enter: Some((Move::Pop, By::Word, s(0.25))), ..t("One year of work", "Archivo Black", 0.06) })), s(0.2), s(4.0));
    c.place.y = (-0.3).into();
    d.p.lay(c, None);
    d.music("harbour", 0.0, 10.0, -8.0)?;
    for (x, at, db) in [("whoosh", 1.2, -9.0), ("whoosh", 6.2, -9.0), ("ding", 8.3, -10.0)] { d.sound(x, at, db)?; }
    Some(())
}
fn page(d: &mut Desk) -> Option<()> {
    for (at, long) in [(0.0, 3.0), (3.0, 3.0), (6.0, 3.0)] { let c = d.hole(at, long, 1.0, 1.05)?; if at > 0.0 { d.cut(c, "fade", 0.4); } }
    Some(())
}

/// Whether this clip only keeps a place free.
pub fn is_hole(p: &Project, c: &Clip) -> bool { matches!(c.what, What::Image { media } if p.media(media).is_some_and(|m| m.path.replace('\\', "/").contains("/holes/hole-"))) }
/// Puts a film or picture into such a place, and wherever the same place is shown once more. It covers the frame and lasts as long as planned.
pub fn fill(p: &mut Project, id: Id, media: Id) -> bool {
    let (Some(c), Some(m)) = (p.clip(id).cloned(), p.media(media).cloned()) else { return false };
    if !is_hole(p, &c) || m.kind == MediaKind::Sound { return false; }
    let was = c.what.media();
    let frame = p.w as f32 / p.h as f32;
    let k = if m.w > 0 { let a = m.w as f32 / m.h as f32; (a / frame).max(frame / a) } else { 1.0 };
    let ids: Vec<Id> = p.clips().filter(|x| x.what.media() == was && is_hole(p, x)).map(|x| x.id).collect();
    for i in ids {
        let Some(c) = p.clip_mut(i) else { continue };
        c.what = if m.endless() { What::Image { media } } else { What::Film { media } };
        c.name.clear();
        c.from = 0;
        c.place.size.v *= k;
        for q in &mut c.place.size.keys { q.v *= k; }
        // A film that is too short goes slower, down to a third.
        if !m.endless() && m.long < c.long { c.speed = (m.long as f32 / c.long as f32).max(0.34).into(); let most = (m.long as f64 / c.speed.at(0) as f64) as T; c.long = c.long.min(most.max(SEC / 10)); }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plans_are_whole_and_take_clips() {
        for (i, plan) in ALL.iter().enumerate() {
            let mut p: Project = make(i).unwrap_or_else(|| panic!("{}", plan.name));
            let secs = p.end() as f64 / SEC as f64;
            let want: f64 = plan.about.split(' ').next().unwrap().parse().unwrap();
            assert!((secs - want).abs() < 0.2, "{}: {secs}", plan.name);
            let n = p.clips().filter(|c| is_hole(&p, c)).count();
            assert!(n >= 2);
            // The lowest track has no gaps.
            let t = &p.pictures[0];
            assert!(t.clips.windows(2).all(|c| c[0].end() == c[1].at), "{}", plan.name);
            for c in p.clips() { if let Some(k) = &c.cut { assert!(fx::transition(&k.kind).is_some(), "{} {}", plan.name, k.kind); } if let What::Text(t) = &c.what { assert!(!t.s.is_empty()); } }
            let model = (**p.media(p.clips().find(|c| is_hole(&p, c)).unwrap().what.media().unwrap()).unwrap()).clone();
            let film = p.add_media(Media { kind: MediaKind::Film, long: 2 * SEC, w: 1280, h: 720, path: "/x/a.mkv".into(), ..model });
            let id = p.clips().find(|c| is_hole(&p, c)).unwrap().id;
            assert!(fill(&mut p, id, film));
            let c = p.clip(id).unwrap();
            assert!(matches!(c.what, What::Film { .. }) && !is_hole(&p, c));
            let cover = if plan.tall { (16.0 / 9.0) / (9.0 / 16.0) } else { 1.0 };
            assert!(c.place.size.at(0) >= cover - 0.01, "{} {}", plan.name, c.place.size.at(0));
        }
    }
}
