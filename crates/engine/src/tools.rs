//! Helpers that do a piece of editing in one go: pauses out, wide to vertical, zoom to the clicks, before and after.
//! Everything they make is ordinary keys and clips, so that it can be changed afterwards.
use outtake_core::{edit::joined, fx::effect, moves::{By, Move}, *};
use outtake_ff::{Reader, Want};
use std::{collections::HashMap, path::Path};

/// The time inside of a clip at which this place of the file is seen.
pub fn when(c: &Clip, src: T) -> T {
    let (mut lo, mut hi) = (0, c.long);
    while hi - lo > 1 { let m = (lo + hi) / 2; if (c.source(m) <= src) != c.back { lo = m } else { hi = m } }
    lo
}
/// Stretches of the file (in seconds) as stretches of the timeline, as far as the clip shows them.
fn onto(c: &Clip, v: &[(f64, f64)]) -> Vec<(T, T)> {
    let (a, z) = (c.from, c.from + c.span());
    v.iter().filter_map(|(f, t)| { let (f, t) = (from_secs(*f).max(a), from_secs(*t).min(z)); (t > f).then(|| { let (x, y) = (when(c, f), when(c, t)); (c.at + x.min(y), c.at + x.max(y)) }) }).collect()
}
fn both(a: &[(T, T)], b: &[(T, T)]) -> Vec<(T, T)> { a.iter().flat_map(|x| b.iter().filter_map(move |y| { let r = (x.0.max(y.0), x.1.min(y.1)); (r.1 > r.0).then_some(r) })).collect() }
/// Stretches in which none of these sounds says anything. `quiet` gives the pauses of a file, in seconds.
pub fn pauses(p: &Project, sounds: &[Id], least: T, quiet: &dyn Fn(Id, usize) -> Vec<(f64, f64)>) -> Vec<(T, T)> {
    let clips: Vec<&std::sync::Arc<Clip>> = sounds.iter().filter_map(|i| p.clip(*i)).filter(|c| c.is_sound()).collect();
    let Some((a, z)) = clips.iter().map(|c| (c.at, c.end())).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) else { return vec![] };
    let mut all = vec![(a, z)];
    for c in clips {
        let What::Sound { media, stream } = c.what else { continue };
        let mut v = onto(c, &quiet(media, stream));
        // Before and after a clip it says nothing either.
        if c.at > a { v.push((a, c.at)); }
        if c.end() < z { v.push((c.end(), z)); }
        all = both(&all, &joined(v));
    }
    let f = p.fps;
    joined(all).into_iter().map(|(a, b)| (f.snap(a), f.snap(b))).filter(|(a, b)| b - a >= least).collect()
}
pub fn cut_pauses(p: &mut Project, v: &[(T, T)]) { for (a, b) in v.iter().rev() { p.cut_out(*a, *b); } }

/// Where something happens in a film: for moments of the file (in microseconds) how far from the left, 0 to 1, and how sure that is.
pub fn action(path: &Path, from: i64, to: i64, stop: &dyn Fn() -> bool, tell: &dyn Fn(f32)) -> Option<Vec<(i64, f32, f32)>> {
    const W: usize = 64;
    let mut r = Reader::open(path, Want { card: true, fit: None, threads: 0, rgba: false }).or_else(|_| Reader::open(path, Want { card: false, fit: None, threads: 0, rgba: false })).ok()?;
    let step = 200_000;
    let mut was: Option<Vec<f32>> = None;
    let mut out = vec![];
    let mut t = from;
    while t <= to {
        if stop() { return None; }
        tell((t - from) as f32 / (to - from).max(1) as f32);
        let Ok(Some(f)) = r.at_or(t, stop) else { break };
        let (w, h, d) = f.raw.small(W, W)?;
        let g: Vec<f32> = d.chunks_exact(4).map(|p| p[0] as f32 * 0.3 + p[1] as f32 * 0.6 + p[2] as f32 * 0.1).collect();
        if let Some(b) = was.filter(|b| b.len() == g.len()) {
            // What the whole picture does together, such as a turning camera, doesn't count.
            let mut diff: Vec<f32> = g.iter().zip(&b).map(|(a, b)| (a - b).abs()).collect();
            let mut s = diff.clone();
            s.sort_by(f32::total_cmp);
            let base = s[s.len() * 6 / 10] + 3.0;
            for d in &mut diff { *d = (*d - base).max(0.0); }
            let (mut sum, mut x) = (0.0f32, 0.0f32);
            for (i, d) in diff.iter().enumerate() { let row = i / w; let edge = 1.0 - 0.35 * ((row as f32 + 0.5) / h as f32 * 2.0 - 1.0).abs(); sum += d * edge; x += d * edge * ((i % w) as f32 + 0.5) / w as f32; }
            if sum > 0.0 { out.push((f.t, x / sum, (sum / (w * h) as f32 / 4.0).min(1.0))); }
        }
        was = Some(g);
        t += step;
    }
    Some(out)
}
/// Follows one thing through a film, from a moment on: where its middle is, 0 to 1 both ways, for every picture. Ends early when it is lost.
/// What it looks like is learned on the way, since things turn and the light changes.
pub fn track(path: &Path, from: i64, to: i64, start: (f32, f32), stop: &dyn Fn() -> bool, tell: &dyn Fn(f32)) -> Option<Vec<(i64, f32, f32)>> {
    const W: usize = 480;
    const N: isize = 14;
    let mut r = Reader::open(path, Want { card: true, fit: None, threads: 0, rgba: false }).or_else(|_| Reader::open(path, Want { card: false, fit: None, threads: 0, rgba: false })).ok()?;
    let mut look: Vec<f32> = vec![];
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut vx, mut vy) = (0.0f32, 0.0f32);
    let (mut out, mut bad, mut t, mut last) = (vec![], 0, from, i64::MIN);
    // A piece of the picture around a point, evened out: middle 0, spread 1.
    let piece = |g: &[f32], w: usize, h: usize, cx: isize, cy: isize| -> Vec<f32> {
        let mut v: Vec<f32> = Vec::with_capacity(((N * 2 + 1) * (N * 2 + 1)) as usize);
        for dy in -N..=N { for dx in -N..=N { v.push(g[(cy + dy).clamp(0, h as isize - 1) as usize * w + (cx + dx).clamp(0, w as isize - 1) as usize]); } }
        let m = v.iter().sum::<f32>() / v.len() as f32;
        let s = (v.iter().map(|a| (a - m) * (a - m)).sum::<f32>() / v.len() as f32).sqrt().max(1.0);
        for a in &mut v { *a = (*a - m) / s; }
        v
    };
    while t < to {
        if stop() { return None; }
        tell((t - from) as f32 / (to - from).max(1) as f32);
        let Ok(Some(f)) = r.at_or(t, stop) else { break };
        t = f.t.max(t) + 15_000;
        if f.t <= last { continue; }
        last = f.t;
        let (w, h, d) = f.raw.small(W, W)?;
        let g: Vec<f32> = d.chunks_exact(4).map(|p| p[0] as f32 * 0.3 + p[1] as f32 * 0.5 + p[2] as f32 * 0.2).collect();
        if look.is_empty() { (x, y) = (start.0 * w as f32, start.1 * h as f32); look = piece(&g, w, h, x as isize, y as isize); out.push((f.t, start.0, start.1)); continue; }
        let score = |cx: isize, cy: isize| { let p = piece(&g, w, h, cx, cy); p.iter().zip(&look).map(|(a, b)| a * b).sum::<f32>() / p.len() as f32 };
        // Where it was heading, coarsely around that, then finely.
        let (gx, gy) = ((x + vx).round() as isize, (y + vy).round() as isize);
        let reach = 12 + bad * 6;
        let mut best = (-2.0f32, gx, gy);
        let mut try_ = |cx: isize, cy: isize, best: &mut (f32, isize, isize)| { if cx < 0 || cy < 0 || cx >= w as isize || cy >= h as isize { return; } let far = ((cx - gx).pow(2) + (cy - gy).pow(2)) as f32; let s = score(cx, cy) - far * 0.0002; if s > best.0 { *best = (s, cx, cy); } };
        for dy in (-reach..=reach).step_by(3) { for dx in (-reach..=reach).step_by(3) { try_(gx + dx, gy + dy, &mut best); } }
        let (bx, by) = (best.1, best.2);
        for dy in -2..=2 { for dx in -2..=2 { if dx != 0 || dy != 0 { try_(bx + dx, by + dy, &mut best); } } }
        if best.0 < 0.55 { bad += 1; if bad > 12 { break; } vx *= 0.8; vy *= 0.8; x = (x + vx).clamp(0.0, w as f32 - 1.0); y = (y + vy).clamp(0.0, h as f32 - 1.0); continue; }
        bad = 0;
        // Between two dots, by the slope to either side.
        let fine = |a: f32, b: f32, c: f32| { let d = a - 2.0 * b + c; if d.abs() < 1e-5 { 0.0 } else { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } };
        let b = score(best.1, best.2);
        let nx = best.1 as f32 + fine(score(best.1 - 1, best.2), b, score(best.1 + 1, best.2));
        let ny = best.2 as f32 + fine(score(best.1, best.2 - 1), b, score(best.1, best.2 + 1));
        (vx, vy) = (vx * 0.4 + (nx - x) * 0.6, vy * 0.4 + (ny - y) * 0.6);
        (x, y) = (nx, ny);
        if b > 0.8 { let p = piece(&g, w, h, best.1, best.2); for (l, p) in look.iter_mut().zip(p) { *l = *l * 0.94 + p * 0.06; } }
        out.push((f.t, x / w as f32, y / h as f32));
    }
    Some(out)
}
/// Only the keys that are needed: what lies closer than this to a straight line goes.
pub fn thin(v: &[(T, f32)], off: f32) -> Vec<(T, f32)> {
    if v.len() < 3 { return v.to_vec(); }
    let (a, z) = (v[0], v[v.len() - 1]);
    let (i, far) = v.iter().enumerate().map(|(i, p)| { let u = (p.0 - a.0) as f32 / (z.0 - a.0).max(1) as f32; (i, (p.1 - (a.1 + (z.1 - a.1) * u)).abs()) }).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    if far <= off { return vec![a, z]; }
    let mut l = thin(&v[..=i], off);
    l.pop();
    l.extend(thin(&v[i..], off));
    l
}
/// Follows it the way a calm person with a camera would: stays where it is while things stay in view, and moves on softly when they leave.
/// Times count from the start of the clip. `half` is how much is seen to each side.
pub fn calm(points: &[(T, f32, f32)], half: f32, long: T) -> Vec<(T, f32)> {
    let lim = |x: f32| x.clamp(half.min(0.5), 1.0 - half.min(0.5));
    if points.is_empty() { return vec![(0, 0.5)]; }
    // The middle of what happens within a second and a half.
    let near = |t: T| { let (mut s, mut x) = (0.02f32, 0.02 * 0.5f32); for p in points { let d = (p.0 - t).abs() as f32 / (0.75 * SEC as f32); if d < 1.0 { let k = p.2 * (1.0 - d); s += k; x += p.1 * k; } } x / s };
    let mut now = lim(near(0));
    let mut out = vec![(0, now)];
    let mut free = 0;
    let mut t = 0;
    while t < long {
        let want = lim(near(t));
        if t >= free && (want - now).abs() > half * 0.55 {
            // It looks a little ahead, so that it arrives in time.
            let to = lim(near(t + SEC * 9 / 10));
            let take = (((to - now).abs() as f64 / half as f64 * 0.7).clamp(0.45, 1.2) * SEC as f64) as T;
            let a = (t - SEC / 5).max(out.last().unwrap().0);
            if a > out.last().unwrap().0 { out.push((a, now)); }
            now = to;
            out.push(((a + take).min(long), now));
            free = a + take + SEC / 2;
        }
        t += SEC / 10;
    }
    out
}
pub fn soft(v: impl IntoIterator<Item = (T, f32)>) -> Anim { let mut a = Anim::new(0.0); a.keys = v.into_iter().map(|(t, v)| Key { t, v, ease: Ease::Soft }).collect(); a.keys.dedup_by_key(|k| k.t); if a.keys.len() == 1 { a = Anim::new(a.keys[0].v); } a }

/// Gives the project another shape. Films and pictures that filled it before fill it again, and follow `paths`: for each clip the times and how far from the left.
pub fn reshape(p: &mut Project, w: u32, h: u32, paths: &HashMap<Id, Vec<(T, f32)>>) {
    let (was, now) = (p.w as f32 / p.h as f32, w as f32 / h as f32);
    let media: HashMap<Id, f32> = p.media.iter().filter(|m| m.w > 0).map(|m| (m.id, if m.turn % 180 == 0 { m.w as f32 / m.h as f32 } else { m.h as f32 / m.w as f32 })).collect();
    p.w = w;
    p.h = h;
    let ids: Vec<Id> = p.pictures.iter().flat_map(|t| t.clips.iter().map(|c| c.id)).collect();
    for id in ids {
        let Some(c) = p.clip_mut(id) else { continue };
        let own = c.what.media().and_then(|m| media.get(&m).copied()).filter(|_| matches!(c.what, What::Film { .. } | What::Image { .. }));
        if let Some(a) = own {
            // How large it is when it just fits, against what fills the shape.
            let fill = |to: f32| (a / to).max(to / a);
            let k0 = c.place.size.at(0);
            let filled = k0 >= fill(was) * 0.98 && c.place.x.at(0).abs() < 0.3 && c.place.y.at(0).abs() < 0.3;
            if filled {
                let k = fill(now) / fill(was);
                scale(&mut c.place.size, k);
                let path = paths.get(&id).cloned().unwrap_or_else(|| vec![(0, 0.5)]);
                // The picture is this wide, in heights of the film.
                let long = c.long;
                let size = c.place.size.clone();
                let base = |t: T| (now / a).min(1.0) * size.at(t.min(long)) * a;
                c.place.x = soft(path.into_iter().map(|(t, u)| { let wide = base(t); let room = ((wide - now) * 0.5).max(0.0); (t, (-(u - 0.5) * wide).clamp(-room, room)) }));
                if !c.place.y.moves() { c.place.y = 0.0.into(); }
                continue;
            }
            scale(&mut c.place.size, ((was / a).min(1.0) / (now / a).min(1.0)) * if now < was { 0.8 } else { 1.0 });
        }
        if let What::Text(t) = &mut c.what && now < was { let t = std::sync::Arc::make_mut(t); t.size *= 0.62; t.width = t.width.max(0.88); }
        if let What::Shape(s) = &mut c.what && now < was { if s.w.at(0) >= was * 0.98 { s.w = (now * 1.02).into(); } else { scale(&mut s.w, (now / was).max(0.6)); } }
        let k = now / was;
        for key in &mut c.place.x.keys { key.v *= k; }
        c.place.x.v *= k;
        // Side by side is no longer possible: one above the other is.
    }
}
fn scale(a: &mut Anim, k: f32) { a.v *= k; for x in &mut a.keys { x.v *= k; } }

/// Goes close to where somebody clicks and comes back afterwards. `clicks` are times inside of the clip with the place in the picture.
pub fn zoom_to(p: &mut Project, id: Id, clicks: &[(T, f32, f32)], strength: f32) -> usize {
    let (now, long) = (p.w as f32 / p.h as f32, p.clip(id).map_or(0, |c| c.long));
    let a = p.clip(id).and_then(|c| c.what.media()).and_then(|m| p.media(m)).map_or(now, |m| m.w.max(1) as f32 / m.h.max(1) as f32);
    let mut v: Vec<&(T, f32, f32)> = clicks.iter().filter(|c| c.0 >= 0 && c.0 < long).collect();
    v.sort_by_key(|c| c.0);
    let Some(c) = p.clip_mut(id) else { return 0 };
    let k0 = c.place.size.at(0);
    let (hw, hh) = ((now / a).min(1.0) * a * k0, (now / a).min(1.0) * k0);
    let k = 1.0 + strength;
    let at = |u: f32, w: f32| (-(u - 0.5) * w * k).clamp(-(w * k - w) * 0.5, (w * k - w) * 0.5);
    let (mut size, mut x, mut y): (Vec<(T, f32)>, Vec<(T, f32)>, Vec<(T, f32)>) = (vec![(0, k0)], vec![(0, 0.0)], vec![(0, 0.0)]);
    let (ahead, stay, go) = (SEC * 45 / 100, SEC * 12 / 10, SEC * 6 / 10);
    let (mut i, mut n) = (0, 0);
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1].0 - v[j].0 < SEC * 5 / 2 { j += 1; }
        let from = (v[i].0 - ahead - go / 2).max(size.last().unwrap().0 + 1);
        let there = (from + go).min(long - 1);
        size.push((from, k0)); size.push((there, k0 * k));
        x.push((from, 0.0)); x.push((there, at(v[i].1, hw)));
        y.push((from, 0.0)); y.push((there, at(v[i].2, hh)));
        // Further clicks of the same group: over to them, if they aren't close by anyway.
        let mut spot = (v[i].1, v[i].2);
        for c in &v[i + 1..=j] {
            if (c.1 - spot.0).abs() + (c.2 - spot.1).abs() < 0.22 { continue; }
            let a = (c.0 - go).max(x.last().unwrap().0 + 1);
            let (lx, ly) = (x.last().unwrap().1, y.last().unwrap().1);
            x.push((a, lx)); y.push((a, ly));
            let b = c.0.max(a + SEC / 4).min(long - 1);
            x.push((b, at(c.1, hw))); y.push((b, at(c.2, hh)));
            spot = (c.1, c.2);
        }
        let off = v[j].0 + stay;
        let next = v.get(j + 1).map_or(long, |c| c.0 - ahead - go);
        if off + go < next.min(long) {
            let off = off.max(x.last().unwrap().0 + 1);
            let (ls, lx, ly) = (size.last().unwrap().1, x.last().unwrap().1, y.last().unwrap().1);
            size.push((off, ls)); size.push((off + go, k0));
            x.push((off, lx)); x.push((off + go, 0.0));
            y.push((off, ly)); y.push((off + go, 0.0));
        }
        i = j + 1;
        n += 1;
    }
    if n > 0 { (c.place.size, c.place.x, c.place.y) = (soft(size), soft(x), soft(y)); }
    n
}

/// Lays the second clip over the first and lets a line wander across: before on the left, after on the right.
pub fn compare(p: &mut Project, before: Id, after: Id, words: [&str; 2]) -> Option<Id> {
    let (a, b) = (p.clip(before)?.clone(), p.clip(after)?.clone());
    let long = a.long.min(b.long);
    let mut top = (*b).clone();
    p.take(&p.tied(&[after]));
    let ids = p.tied(&[before]);
    p.trim(&ids, false, long - a.long, false);
    let wide = p.w as f32 / p.h as f32;
    top.at = a.at;
    top.long = long;
    top.link = 0;
    let s = |k: f64| (long as f64 * k) as T;
    let line = |k: f32| soft([(0, wide * 0.52), (s(0.12), wide * 0.52), (s(0.32), -wide * 0.18), (s(0.62), wide * 0.22), (s(0.82), 0.0)].map(|(t, v)| (t, v * k)));
    let id = p.id();
    top.masks = vec![Mask { id, kind: MaskKind::Half, x: line(1.0), y: 0.0.into(), w: 1.0.into(), h: 1.0.into(), turn: 0.0.into(), soft: 0.0.into(), round: 0.0.into(), not: false, points: vec![], rides: false }];
    let over = p.track_of(before).and_then(|t| p.pictures.iter().position(|x| x.id == t.id)).map(|i| i + 1).unwrap_or(0);
    let on = match p.pictures.get(over) { Some(t) if !t.locked && t.free(a.at, a.at + long, &[]) => t.id, _ => p.add_track(false, over) };
    p.lay(top, Some(on));
    // The line itself.
    let n = p.id();
    let mut l = Clip::new(n, What::Shape(Shape { w: 0.006.into(), h: 1.02.into(), ..Shape::new(Figure::Box) }), a.at, long);
    l.place.x = line(1.0);
    p.lay(l, None);
    for (i, w) in words.into_iter().enumerate() {
        let n = p.id();
        let mut c = Clip::new(n, What::Text(std::sync::Arc::new(Text { s: w.into(), font: "Montserrat".into(), size: 0.055, back: Some([0.0, 0.0, 0.0, 0.55]), back_round: 0.4, back_pad: 0.4, enter: Some((Move::Fade, By::All, SEC / 4)), ..Default::default() })), a.at, long);
        c.place.x = ((wide * 0.5 - 0.17) * if i == 0 { -1.0 } else { 1.0 }).into();
        c.place.y = 0.4.into();
        p.lay(c, None);
    }
    Some(after)
}
/// A strong moment in one go: the picture jumps closer, shakes and splits its colours for half a second.
pub fn punch(p: &mut Project, id: Id, t: T) {
    let ids = [p.id(), p.id()];
    let Some(c) = p.clip_mut(id) else { return };
    let k = |v: &[(f64, f32, Ease)]| { let mut a = Anim::new(v[0].1); a.keys = v.iter().map(|x| Key { t: t + from_secs(x.0), v: x.1, ease: x.2 }).collect(); a };
    let now = c.place.size.at(t);
    for (d, m, e) in [(-0.02, 1.0, Ease::Hold), (0.0, 1.28, Ease::Out), (0.5, 1.0, Ease::Soft)] { let x = (t + from_secs(d)).max(0); c.place.size.key(x, now * m); if let Some(i) = c.place.size.near(x, 1) { c.place.size.keys[i].ease = e; } }
    let mut add = |id: Id, kind: &str, n: usize, a: Anim| if effect(kind).is_some() { let mut f = Fx::new(id, kind); f.p[n] = a; c.fx.push(f); };
    add(ids[0], "shake", 0, k(&[(-0.02, 0.0, Ease::Hold), (0.0, 80.0, Ease::Out), (0.55, 0.0, Ease::Hold)]));
    add(ids[1], "split", 0, k(&[(-0.02, 0.0, Ease::Hold), (0.0, 36.0, Ease::Out), (0.4, 0.0, Ease::Hold)]));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn film(p: &mut Project, long: f64) -> (Id, Id) {
        let m = p.id();
        p.media.push(std::sync::Arc::new(Media { id: m, path: "a.mkv".into(), near: String::new(), kind: MediaKind::Film, long: from_secs(long), w: 1920, h: 1080, turn: 0, fps: None, alpha: false, gop: 0, codec: String::new(), sounds: vec![Voice { stream: 1, ..Default::default() }], take: None }));
        let ids = p.add_file(m, 0, None, None);
        (ids[0], *ids.iter().find(|i| p.clip(**i).unwrap().is_sound()).unwrap())
    }
    #[test]
    fn pauses_are_found_and_cut() {
        let mut p = Project::new("", 1920, 1080, Fps::new(60));
        let (_, s) = film(&mut p, 10.0);
        let v = pauses(&p, &[s], SEC / 2, &|_, _| vec![(2.0, 4.0), (6.0, 6.2), (8.0, 10.0)]);
        assert_eq!(v, vec![(2 * SEC, 4 * SEC), (8 * SEC, 10 * SEC)]);
        cut_pauses(&mut p, &v);
        assert_eq!(p.end(), 6 * SEC);
        assert_eq!(p.pictures[0].clips.len(), 2);
        assert_eq!(p.pictures[0].clips[1].from, 4 * SEC);
        // Twice as fast: pauses are half as long.
        let mut p = Project::new("", 1920, 1080, Fps::new(60));
        let (f, s) = film(&mut p, 10.0);
        p.pace(&p.tied(&[f]), 2.0);
        assert_eq!(pauses(&p, &[s], SEC / 2, &|_, _| vec![(2.0, 4.0)]), vec![(SEC, 2 * SEC)]);
    }
    #[test]
    fn standing_up_fills_the_picture_and_follows() {
        let mut p = Project::new("", 1920, 1080, Fps::new(60));
        let (f, _) = film(&mut p, 10.0);
        reshape(&mut p, 1080, 1920, &HashMap::from([(f, vec![(0, 0.5), (SEC, 1.0)])]));
        let c = p.clip(f).unwrap();
        let k = c.place.size.at(0);
        assert!((k - (16.0f32 / 9.0).powi(2)).abs() < 0.01, "{k}");
        assert_eq!(c.place.x.at(0), 0.0);
        // As far to the right as it goes without showing an edge.
        assert!((c.place.x.at(SEC) + (16.0 / 9.0 - 9.0 / 16.0) / 2.0).abs() < 0.01, "{}", c.place.x.at(SEC));
        reshape(&mut p, 1920, 1080, &HashMap::new());
        assert!((p.clip(f).unwrap().place.size.at(0) - 1.0).abs() < 0.01);
    }
    #[test]
    fn the_camera_stays_calm() {
        let still: Vec<(T, f32, f32)> = (0..50).map(|i| (i * SEC / 5, 0.5 + if i % 2 == 0 { 0.03 } else { -0.03 }, 1.0)).collect();
        assert_eq!(calm(&still, 0.16, 10 * SEC).len(), 1);
        let moves: Vec<(T, f32, f32)> = (0..50).map(|i| (i * SEC / 5, if i < 25 { 0.3 } else { 0.8 }, 1.0)).collect();
        let v = calm(&moves, 0.16, 10 * SEC);
        assert!(v.len() <= 5 && (v[0].1 - 0.3).abs() < 0.03 && (v.last().unwrap().1 - 0.8).abs() < 0.05, "{v:?}");
        assert!(v.windows(2).all(|w| w[1].0 > w[0].0));
    }
    #[test]
    fn clicks_zoom_in_and_out_again() {
        let mut p = Project::new("", 1920, 1080, Fps::new(60));
        let (f, _) = film(&mut p, 20.0);
        assert_eq!(zoom_to(&mut p, f, &[(3 * SEC, 0.9, 0.5), (4 * SEC, 0.9, 0.52), (12 * SEC, 0.1, 0.1)], 0.6), 2);
        let c = p.clip(f).unwrap();
        assert!((c.place.size.at(3 * SEC) - 1.6).abs() < 0.01 && (c.place.size.at(8 * SEC) - 1.0).abs() < 0.01 && c.place.x.at(3 * SEC) < -0.3, "{:?}", c.place.x);
        // Never an empty edge.
        for i in 0..200 { let t = i * SEC / 10; let k = c.place.size.at(t); assert!(c.place.x.at(t).abs() <= (k - 1.0) * 16.0 / 9.0 / 2.0 + 0.02, "{i}"); }
        assert!(c.place.size.keys.windows(2).all(|w| w[1].t > w[0].t));
    }
    #[test]
    fn comparing_lays_one_over_the_other() {
        let mut p = Project::new("", 1920, 1080, Fps::new(60));
        let (a, _) = film(&mut p, 6.0);
        let m = p.media[0].id;
        let b = p.add_file(m, 6 * SEC, None, None)[0];
        let top = compare(&mut p, a, b, ["Before", "After"]).unwrap();
        assert_eq!((p.clip(top).unwrap().at, p.clip(top).unwrap().long, p.end()), (0, 6 * SEC, 6 * SEC));
        assert_eq!(p.clip(top).unwrap().masks.len(), 1);
    }
}
