use outtake_core::*;
use std::sync::Arc;

struct Dice(u64);
impl Dice { fn n(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } fn t(&mut self, n: T) -> T { self.n(n as u64) as T } }

fn film(p: &mut Project, long: T, sounds: usize) -> Id {
    let n = p.media.len();
    p.add_media(Media { id: 0, path: format!("/a{n}.mkv"), near: String::new(), kind: MediaKind::Film, long, w: 1920, h: 1080, turn: 0, fps: Some(Fps::new(60)), alpha: false, gop: SEC, codec: "h264".into(), sounds: (0..sounds).map(|i| Voice { stream: i + 1, name: format!("s{i}") }).collect(), take: None })
}
fn sound(p: &Project) {
    for t in p.tracks() { for w in t.clips.windows(2) { assert!(w[0].end() <= w[1].at, "overlap {:?}", (w[0].id, w[0].at, w[0].end(), w[1].id, w[1].at)); } }
    let mut ids = std::collections::HashSet::new();
    for t in &p.sounds { for c in &t.clips { assert!(c.is_sound()); } }
    for c in p.clips() {
        assert!(ids.insert(c.id));
        assert!(c.long >= SHORTEST && c.at >= 0, "{} {}", c.at, c.long);
        if c.what.runs() { let m = p.media(c.what.media().unwrap()).unwrap(); assert!(c.from >= 0 && c.from + c.span() <= m.long + 8 + (c.speed.at(c.long) * 8.0) as T, "{} + {} > {}", c.from, c.span(), m.long); }
        if let Some(x) = &c.cut { assert!(p.before(c.id).is_some() && x.long <= p.cut_room(c.id)); }
    }
}

#[test]
fn a_thousand_random_changes_keep_the_timeline_sound() {
    for seed in 1..60u64 {
        let mut d = Dice(seed * 7919);
        let mut p = Project::new("x", 1920, 1080, Fps::new(60));
        let m = [film(&mut p, 20 * SEC, 2), film(&mut p, 3 * SEC, 1), film(&mut p, 60 * SEC, 0)];
        for step in 0..400 {
            let ids: Vec<Id> = p.clips().map(|c| c.id).collect();
            let one = if ids.is_empty() { 0 } else { ids[d.n(ids.len() as u64) as usize] };
            let tied = p.tied(&[one]);
            match d.n(17) {
                0 | 1 => { let at = d.t(40 * SEC); p.add_file(m[d.n(3) as usize], at, None, None); }
                2 | 3 => { let t = d.t(40 * SEC); p.split(&ids, t); }
                4 | 5 => { let by = d.t(20 * SEC) - 10 * SEC; let k = d.n(5) as i32 - 2; p.shove(&tied, by, [k, d.n(3) as i32 - 1], false); }
                6 => { let by = d.t(20 * SEC) - 10 * SEC; p.shove(&tied, by, [0, 0], true); }
                7 | 8 => { let by = d.t(6 * SEC) - 3 * SEC; let l = d.n(2) == 0; p.trim(&tied, l, by, false); }
                9 => { let by = d.t(6 * SEC) - 3 * SEC; let l = d.n(2) == 0; p.trim(&tied, l, by, true); }
                10 => p.remove(&tied, d.n(2) == 0),
                11 => { let r = [0.25, 0.5, 2.0, 8.0][d.n(4) as usize]; p.pace(&tied, r); }
                12 => { let a = d.t(30 * SEC); let b = a + d.t(4 * SEC); p.cut_out(a, b); }
                13 => { if p.cut_room(one) > SHORTEST * 4 { let r = p.cut_room(one); p.clip_mut(one).unwrap().cut = Some(Cut { kind: "fade".into(), long: r / 2, p: vec![] }); } }
                14 => { let c: Vec<_> = p.clone().take(&tied); let at = d.t(30 * SEC); p.paste(&c, at); }
                15 => { let by = d.t(4 * SEC) - 2 * SEC; p.slip(&tied, by); }
                _ => { if let Some(c) = p.clip_mut(one) { if d.n(3) == 0 { c.back = !c.back; } let l = c.long; for _ in 0..3 { let t = d.t(l); let v = d.n(100) as f32 / 50.0; c.place.x.keys.is_empty().then(|| c.place.x.key(0, 0.5)); c.place.x.key(t, v); } } }
            }
            if ids.len() > 60 { p.remove(&ids[..40], false); }
            sound(&p);
            if step % 50 == 0 { let q = Project::load(&p.save()).unwrap(); assert_eq!(p.save(), q.save()); }
        }
    }
}
#[test]
fn cutting_a_clip_changes_nothing_to_see() {
    let mut p = Project::new("x", 1920, 1080, Fps::new(60));
    let m = film(&mut p, 20 * SEC, 1);
    let ids = p.add_file(m, SEC, None, None);
    let c = p.clip_mut(ids[0]).unwrap();
    for (i, e) in Ease::ALL.into_iter().enumerate() { c.place.x.key(i as T * SEC, (i % 3) as f32); let n = c.place.x.keys.len() - 1; c.place.x.keys[n].ease = e; c.place.x.key((i as T + 1) * SEC, ((i + 1) % 3) as f32); }
    c.speed = Anim { v: 1.0, keys: vec![Key { t: 2 * SEC, v: 1.0, ease: Ease::Soft }, Key { t: 5 * SEC, v: 0.25, ease: Ease::Line }, Key { t: 9 * SEC, v: 1.2, ease: Ease::Soft }] };
    let old = p.clip(ids[0]).unwrap().clone();
    let all = |p: &Project, t: T| { let c = p.pictures[0].at(t).map(|i| p.pictures[0].clips[i].clone()).unwrap(); (c.place.x.at(t - c.at), c.source(t - c.at)) };
    let times: Vec<T> = (0..400).map(|i| SEC + i * old.long / 400).collect();
    let before: Vec<_> = times.iter().map(|t| all(&p, *t)).collect();
    for t in [3.3, 4.7, 7.77, 6.1, 12.0] { let ids: Vec<Id> = p.clips().map(|c| c.id).collect(); p.split(&ids, from_secs(t)); }
    assert_eq!(p.pictures[0].clips.len(), 6);
    for (t, b) in times.iter().zip(&before) { let a = all(&p, *t); assert!((a.0 - b.0).abs() < 0.03, "at {}: {} was {}", secs(*t), a.0, b.0); assert!((a.1 - b.1).abs() < SEC / 200, "at {}: {} was {}", secs(*t), secs(a.1), secs(b.1)); }
}
#[test]
fn trimming_keeps_everything_at_its_time() {
    let mut p = Project::new("x", 1920, 1080, Fps::new(60));
    let m = film(&mut p, 20 * SEC, 1);
    let ids = p.add_file(m, 2 * SEC, None, Some((5 * SEC, 15 * SEC)));
    p.clip_mut(ids[0]).unwrap().place.x = Anim { v: 0.0, keys: vec![Key { t: SEC, v: 0.0, ease: Ease::Soft }, Key { t: 6 * SEC, v: 1.0, ease: Ease::Soft }] };
    let see = |p: &Project, t: T| { let c = p.clip(ids[0]).unwrap(); (c.source(t - c.at), c.place.x.at(t - c.at)) };
    let was = see(&p, 7 * SEC);
    assert_eq!(p.trim(&ids, true, 2 * SEC, false), 2 * SEC);
    let now = see(&p, 7 * SEC);
    assert_eq!(was.0, now.0); assert!((was.1 - now.1).abs() < 0.01);
    assert_eq!(p.trim(&ids, true, -SEC * 9, false), -4 * SEC, "no further than the start of the timeline");
    assert_eq!(see(&p, 7 * SEC).0, was.0);
    assert_eq!(p.trim(&ids, false, 99 * SEC, false), 5 * SEC, "no further than the file");
}
#[test]
fn undo_shares_what_did_not_change() {
    let mut p = Project::new("x", 1920, 1080, Fps::new(60));
    let m = film(&mut p, 5 * SEC, 1);
    for i in 0..500 { p.add_file(m, i * 5 * SEC, None, None); }
    let q = p.clone();
    p.clip_mut(q.pictures[0].clips[3].id).unwrap().place.x = 0.5.into();
    let same = p.clips().zip(q.clips()).filter(|(a, b)| Arc::ptr_eq(a, b)).count();
    assert_eq!(same, 999);
}
#[test]
fn time_falls_on_pictures() {
    for f in [Fps::new(24), Fps::new(25), Fps::new(30), Fps::new(60), Fps { n: 30000, d: 1001 }, Fps { n: 60000, d: 1001 }, Fps { n: 24000, d: 1001 }, Fps::new(144)] { for n in 0..100_000i64 { assert_eq!(f.frame(f.time(n)), n, "{f:?}"); } }
    assert_eq!(clock(from_secs(3725.5), Fps::new(60)), "1:02:05:30");
    assert_eq!(us(SEC), 1_000_000);
    assert_eq!(from_us(1_000_000), SEC);
}
#[test]
fn eases_start_and_arrive() { for e in Ease::ALL { assert!((e.at(0.0)).abs() < 1e-3, "{e:?}"); assert!((e.at(1.0) - 1.0).abs() < 1e-3, "{e:?}"); } }
