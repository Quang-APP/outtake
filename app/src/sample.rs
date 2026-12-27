//! A small finished film to look into: everything in it is made by the app itself.
use outtake_core::{moves::{By, Move}, *};
use outtake_engine::{import, store};
use std::{path::PathBuf, sync::Arc};

const ART: [(&str, &str); 3] = [("sea", include_str!("../../assets/art/sea.svg")), ("camp", include_str!("../../assets/art/camp.svg")), ("hero", include_str!("../../assets/art/hero.svg"))];
pub fn art(name: &str) -> Option<PathBuf> {
    let d = store::data().join("sample");
    let f = d.join(format!("{name}.svg"));
    let s = ART.iter().find(|a| a.0 == name)?.1;
    if std::fs::read_to_string(&f).ok().as_deref() != Some(s) { std::fs::create_dir_all(&d).ok()?; std::fs::write(&f, s).ok()?; }
    Some(f)
}
fn keys(k: &[(f64, f32, Ease)]) -> Anim { Anim { v: k[0].1, keys: k.iter().map(|k| Key { t: from_secs(k.0), v: k.1, ease: k.2 }).collect() } }
fn fx(p: &mut Project, kind: &str, set: &[(usize, Anim)]) -> Fx { let id = p.id(); let mut f = Fx::new(id, kind); for (i, a) in set { f.p[*i] = a.clone(); } f }

pub fn make() -> Option<Project> {
    let mut p = Project::new("The Last Catch", 1920, 1080, Fps::new(60));
    let s = |x: f64| from_secs(x);
    let mut m = [0; 3];
    for (i, a) in ART.iter().enumerate() { m[i] = p.add_media(import::look(&art(a.0)?).ok()?); }
    let [sea, camp, hero] = m;
    let (low, high, top) = (p.pictures[0].id, p.pictures[1].id, p.add_track(false, 2));
    use Ease::*;
    let still = |p: &mut Project, media: Id, at: f64, long: f64| { let id = p.id(); Clip::new(id, What::Image { media }, s(at), s(long)) };
    let words = |p: &mut Project, at: f64, long: f64, t: Text| { let id = p.id(); Clip::new(id, What::Text(Arc::new(t)), s(at), s(long)) };
    const K: [f32; 4] = [0.05, 0.05, 0.06, 1.0];

    // A quiet start.
    let mut a = still(&mut p, sea, 0.0, 4.0);
    a.place.size = keys(&[(0.0, 1.04, Soft), (4.0, 1.32, Soft)]);
    a.fx = vec![fx(&mut p, "sway", &[(0, 10.0.into())]), fx(&mut p, "vignette", &[(0, 0.4.into())])];
    p.lay(a, Some(low));
    let mut a = words(&mut p, 0.8, 3.0, Text { s: "The Last Catch".into(), font: "Playfair".into(), size: 0.15, gap: 0.02, shadow_blur: 0.18, shadow_color: [0.02, 0.1, 0.16, 0.7], enter: Some((Move::Blur, By::Letter, s(0.9))), leave: Some((Move::Fade, By::All, s(0.3))), ..Default::default() });
    a.place.y = (-0.12).into();
    p.lay(a, Some(high));

    // The camp.
    let mut a = still(&mut p, camp, 4.0, 4.0);
    a.place.size = keys(&[(0.0, 1.3, Out), (4.0, 1.06, Soft)]);
    a.fx = vec![fx(&mut p, "glow", &[(0, 0.8.into())]), fx(&mut p, "grain", &[(0, 0.14.into())])];
    a.cut = Some(Cut { kind: "whip".into(), long: s(0.5), p: vec![0.0] });
    p.lay(a, Some(low));
    let mut a = still(&mut p, hero, 4.6, 3.4);
    a.place.size = 0.5.into();
    a.place.x = (-0.5).into();
    a.place.y = keys(&[(0.0, -0.9, Bounce), (0.7, 0.2, Soft), (1.6, 0.18, Soft), (2.5, 0.2, Soft), (3.4, 0.18, Soft)]);
    a.place.turn = keys(&[(0.0, -14.0, Spring), (1.4, 0.0, Soft)]);
    a.fx = vec![fx(&mut p, "outline", &[(0, 9.0.into())]), fx(&mut p, "shadow", &[])];
    p.lay(a, Some(high));
    let mut a = words(&mut p, 5.3, 2.7, Text { s: "so cozy".into(), font: "Baloo".into(), size: 0.17, shadow: 0.05, shadow_color: [0.0, 0.0, 0.0, 0.45], shadow_blur: 0.12, alive: 1, enter: Some((Move::Pop, By::Letter, s(0.6))), ..Default::default() });
    a.place.x = 0.05.into();
    a.place.y = (-0.24).into();
    p.lay(a, Some(top));

    // The storm.
    let mut a = still(&mut p, sea, 8.0, 3.0);
    a.place.size = keys(&[(0.0, 1.8, Out), (0.4, 1.35, Soft), (3.0, 1.5, Soft)]);
    a.fx = vec![fx(&mut p, "color", &[(0, (-0.22).into()), (1, 0.25.into()), (2, (-0.35).into()), (3, (-0.5).into())]), fx(&mut p, "shake", &[(0, keys(&[(0.0, 90.0, Out), (1.6, 10.0, Soft)])), (1, 16.0.into())]), fx(&mut p, "split", &[(0, keys(&[(0.0, 46.0, Out), (0.9, 2.0, Soft)]))]), fx(&mut p, "manga", &[(0, keys(&[(0.0, 0.9, Line), (1.4, 0.0, Hold)]))])];
    a.cut = Some(Cut { kind: "flashcut".into(), long: s(0.24), p: vec![] });
    a.smear = 0.5;
    p.lay(a, Some(low));
    let mut a = words(&mut p, 8.1, 1.7, Text { s: "BOOM!".into(), font: "Bangers".into(), size: 0.36, color: [1.0, 0.84, 0.16, 1.0], color2: Some([1.0, 0.42, 0.2, 1.0]), edge: 0.09, edge_color: K, shadow: 0.05, shadow_color: K, enter: Some((Move::Slam, By::All, s(0.3))), leave: Some((Move::Shrink, By::All, s(0.2))), alive: 2, ..Default::default() });
    a.place.turn = (-6.0).into();
    p.lay(a, Some(high));

    // The end card.
    let mut a = still(&mut p, camp, 11.0, 4.0);
    a.place.size = keys(&[(0.0, 1.5, Out), (4.0, 1.62, Soft)]);
    a.fx = vec![fx(&mut p, "blur", &[(0, 16.0.into())]), fx(&mut p, "color", &[(0, (-0.12).into())])];
    a.cut = Some(Cut { kind: "zoom".into(), long: s(0.5), p: vec![] });
    p.lay(a, Some(low));
    let mut a = still(&mut p, hero, 11.4, 3.6);
    a.place.size = 0.62.into();
    a.place.x = 0.52.into();
    a.place.y = 0.1.into();
    a.enter = Some((Move::Up, s(0.5)));
    a.fx = vec![fx(&mut p, "outline", &[(0, 10.0.into())]), fx(&mut p, "shadow", &[])];
    p.lay(a, Some(high));
    let mut a = words(&mut p, 11.6, 3.4, Text { s: "Out this spring".into(), font: "Montserrat".into(), size: 0.1, color: K, back: Some([1.0, 0.84, 0.16, 1.0]), back_round: 0.25, back_pad: 0.34, enter: Some((Move::Left, By::All, s(0.4))), ..Default::default() });
    a.place.x = (-0.3).into();
    p.lay(a, Some(top));

    // Sounds.
    let mut sound = |p: &mut Project, id: &str, at: f64, db: f32, long: Option<f64>, on: Id| -> Option<()> {
        let f = crate::edit::library::made_file(id)?;
        let media = p.add_media(import::look(&f).ok()?);
        let v = p.add_file(media, s(at), Some(on), None);
        for i in v { let c = p.clip_mut(i)?; c.tone.gain = db.into(); if let Some(l) = long { c.long = s(l); c.tone.fall = s(1.2); } }
        Some(())
    };
    let tune = p.sounds[0].id;
    p.track_mut(tune)?.name = crate::i18n::tr("Music").into();
    let hits = p.add_track(true, 1);
    sound(&mut p, "run", 0.0, -9.0, Some(15.0), tune)?;
    for (id, at, db) in [("whoosh", 3.7, -8.0), ("pop", 5.3, -6.0), ("explosion", 8.0, -3.0), ("whoosh", 10.7, -8.0), ("coin", 11.7, -8.0)] { sound(&mut p, id, at, db, None, hits)?; }
    p.marks = vec![Mark { t: s(8.0), name: "Boom".into(), color: 0 }];
    p.tidy();
    Some(p)
}
