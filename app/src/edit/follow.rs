//! Things that follow something in the picture, masks that are shaped right on it, and masks drawn by hand.
use super::*;
use crate::ui::icons::*;
use egui::{Color32, Sense, Stroke, Ui, Vec2};
use outtake_engine::tools;
use super::tools::Then;

/// What is to follow: a whole clip, one of its masks, or the place of one of its effects.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bind { Place(Id), Mask(Id, Id), Point(Id, Id, u8) }
impl Bind { fn clip(&self) -> Id { match self { Bind::Place(c) | Bind::Mask(c, _) | Bind::Point(c, ..) => *c } } }

/// A drawn mask on its way: the clip, and the line so far in heights of the picture from its middle.
pub struct Pen { pub clip: Id, pub line: Vec<Vec2> }

/// Where a mask sits on the picture: its middle, half its size, and its angle. In heights of the picture.
pub struct Seat { pub mid: Vec2, pub half: Vec2, pub angle: f32, turn: f32, k: f32, at: Vec2 }
pub fn seat(c: &Clip, m: &Mask, l: T) -> Seat {
    let (mut turn, mut k, mut at) = (0.0, 1.0, Vec2::ZERO);
    if m.rides { turn = c.place.turn.at(l).to_radians(); k = c.place.size.at(l).max(1e-4); at = vec2(c.place.x.at(l), c.place.y.at(l)); }
    let q = egui::emath::Rot2::from_angle(turn) * vec2(m.x.at(l), m.y.at(l)) * k + at;
    Seat { mid: q, half: vec2(m.w.at(l), m.h.at(l)) * 0.5 * k, angle: turn + m.turn.at(l).to_radians(), turn, k, at }
}
impl Seat {
    /// The numbers of the mask itself for a middle somewhere on the picture.
    pub fn home(&self, q: Vec2) -> Vec2 { egui::emath::Rot2::from_angle(-self.turn) * (q - self.at) / self.k }
    pub fn size(&self, half: Vec2) -> Vec2 { half * 2.0 / self.k }
}

/// Keys from a moment on, in straight lines, in place of what was there.
fn lay(a: &mut Anim, from: T, v: &[(T, f32)]) {
    a.keys.retain(|k| k.t < from - 1);
    for (t, x) in tools::thin(v, 0.0011) { a.key(t, x); if let Some(i) = a.near(t, 0) { a.keys[i].ease = Ease::Line; } }
}
fn smooth(v: &[Vec2]) -> Vec<Vec2> { (0..v.len()).map(|i| if i == 0 || i + 1 == v.len() { v[i] } else { (v[i - 1] + v[i] * 2.0 + v[i + 1]) * 0.25 }).collect() }

impl Editor {
    pub fn aim_at(&mut self, b: Bind) { if self.player.playing() { self.player.stop(); } self.pen = None; self.follow = Some(b); }
    /// A place on the picture was pressed: whatever is there is followed from here to the end of the clip.
    pub fn follow_from(&mut self, q: Vec2) {
        let Some(b) = self.follow.take() else { return };
        let (p, t) = (self.p().clone(), self.t);
        let Some(c) = p.clip(b.clip()).cloned() else { return };
        if t < c.at || t >= c.end() { self.say(tr("Put the playhead on the clip first"), true); return; }
        let (w, h) = (p.w, p.h);
        let on = glam::vec2(w as f32 * 0.5 + q.x * h as f32, h as f32 * 0.5 + q.y * h as f32);
        // Where in a film's own picture a place is, 0 to 1.
        let inside = |s: &[glam::Vec2; 4]| { let m = glam::Mat2::from_cols(s[1] - s[0], s[3] - s[0]); (m.determinant().abs() > 1e-3).then(|| m.inverse() * (on - s[0])).filter(|u| (0.0..=1.0).contains(&u.x) && (0.0..=1.0).contains(&u.y)) };
        let own = !matches!(b, Bind::Place(_)) && matches!(c.what, What::Film { .. });
        let mut found = None;
        for k in p.pictures.iter().rev().filter(|x| p.plays(x)).filter_map(|x| x.at(t).map(|i| x.clips[i].clone())) {
            if !k.on || !matches!(k.what, What::Film { .. }) || (own != (k.id == c.id)) { continue; }
            let s = self.comp.frame(&p, &k, t, w, h).corners;
            if let Some(u) = inside(&s) { found = Some((k, u)); break; }
        }
        let Some((film, u)) = found else { self.say(tr("There is no film at that place to follow"), true); return };
        if film.back { self.say(tr("This film runs backwards. Turn it round, follow, then turn it back."), true); return; }
        let Some(m) = film.what.media().and_then(|m| p.media(m)).cloned() else { return };
        // The picture as it is stored, before it is turned the right way up.
        let u = match m.turn.rem_euclid(360) { 90 | 1 => (u.y, 1.0 - u.x), 180 | 2 => (1.0 - u.x, 1.0 - u.y), 270 | 3 => (1.0 - u.y, u.x), _ => (u.x, u.y) };
        let turn = m.turn.rem_euclid(360);
        let end = film.end().min(c.end());
        let (from, to) = (film.source_us(t - film.at), film.source_us(end - film.at));
        let path = PathBuf::from(&m.path);
        self.work("follow", move |tell, stop| {
            let v = tools::track(&path, from, to, u, stop, tell);
            Some(Box::new(move |ed: &mut Editor| {
                let v = v.unwrap_or_default();
                if v.len() < 3 { ed.say(tr("It was lost at once. Something with clear edges works best."), true); return; }
                let p = ed.p().clone();
                let Some(c) = p.clip(c.id).cloned() else { return };
                let mut at: Vec<(T, Vec2)> = vec![];
                for (us, x, y) in &v {
                    let l = if at.is_empty() { t } else { film.at + tools::when(&film, from_us(*us)) };
                    if at.last().is_some_and(|a| a.0 >= l) { continue; }
                    let (x, y) = match turn { 90 | 1 => (1.0 - y, *x), 180 | 2 => (1.0 - x, 1.0 - y), 270 | 3 => (*y, 1.0 - x), _ => (*x, *y) };
                    let s = ed.comp.frame(&p, &film, l, w, h).corners;
                    let q = s[0] + (s[1] - s[0]) * x + (s[3] - s[0]) * y;
                    at.push((l, vec2((q.x - w as f32 * 0.5) / h as f32, q.y / h as f32 - 0.5)));
                }
                let way: Vec<Vec2> = smooth(&at.iter().map(|a| a.1 - at[0].1).collect::<Vec<_>>());
                let way: Vec<(T, Vec2)> = at.iter().map(|a| a.0 - c.at).zip(way).collect();
                let (l0, last) = (t - c.at, way.last().unwrap().0);
                ed.change(tr("Follow"), None, |p| {
                    let Some(k) = p.clip_mut(c.id) else { return };
                    let mut put = |x: &mut Anim, y: &mut Anim, f: &dyn Fn(T, Vec2) -> Vec2| { let v: Vec<(T, Vec2)> = way.iter().map(|(t, d)| (*t, f(*t, *d))).collect(); lay(x, l0, &v.iter().map(|a| (a.0, a.1.x)).collect::<Vec<_>>()); lay(y, l0, &v.iter().map(|a| (a.0, a.1.y)).collect::<Vec<_>>()); };
                    match b {
                        Bind::Place(_) => { let s = vec2(k.place.x.at(l0), k.place.y.at(l0)); let i = &mut k.place; put(&mut i.x, &mut i.y, &|_, d| s + d); }
                        Bind::Mask(_, id) => if let Some(m) = k.masks.iter_mut().find(|m| m.id == id) { let was = m.clone(); let s = seat(&c, &was, l0).mid; put(&mut m.x, &mut m.y, &|t, d| seat(&c, &was, t).home(s + d)); },
                        Bind::Point(_, id, n) => if let Some(f) = k.fx.iter_mut().find(|f| f.id == id) && f.p.len() > n as usize + 1 { let (a, b) = f.p.split_at_mut(n as usize + 1); let (x, y) = (&mut a[n as usize], &mut b[0]); let s = vec2(x.at(l0), y.at(l0)); let r = h as f32 / w as f32; put(x, y, &|_, d| s + vec2(d.x * r, d.y)); },
                    }
                });
                // Ends well before the clip does: then say where, so that the rest can be done from there.
                if end - (c.at + last) > SEC / 2 { ed.go(c.at + last); ed.say(tr("It was lost here. You can follow something else from this point on."), true); } else { ed.say(tr("It follows now"), false); }
            }) as Then)
        });
    }
    /// The line that was drawn becomes a mask.
    pub fn pen_done(&mut self, pen: Pen) {
        let long = pen.line.windows(2).map(|w| (w[1] - w[0]).length()).sum::<f32>();
        if pen.line.len() < 4 || long < 0.03 { return; }
        let (mut lo, mut hi) = (pen.line[0], pen.line[0]);
        for v in &pen.line { lo = lo.min(*v); hi = hi.max(*v); }
        let (mid, size) = ((lo + hi) * 0.5, (hi - lo).max(vec2(0.004, 0.004)));
        let l = self.t;
        let made = self.change(tr("Mask"), None, |p| {
            let n = p.id();
            let c = p.clip_mut(pen.clip)?;
            let l = (l - c.at).clamp(0, c.long);
            let mut m = Mask { id: n, kind: MaskKind::Pen, x: 0.0.into(), y: 0.0.into(), w: 1.0.into(), h: 1.0.into(), turn: 0.0.into(), soft: 0.01.into(), round: 0.0.into(), not: false, points: vec![], rides: true };
            let s = seat(c, &m, l);
            // Upright on the picture, whatever way the clip is turned.
            m.turn = (-s.turn.to_degrees()).into();
            let (q, z) = (s.home(mid), size / s.k);
            (m.x, m.y, m.w, m.h) = (q.x.into(), q.y.into(), z.x.into(), z.y.into());
            m.points = slim(&pen.line, 0.0016).iter().map(|v| [(v.x - mid.x) / size.x, (v.y - mid.y) / size.y]).collect();
            c.masks.push(m);
            Some((pen.clip, n))
        });
        self.mask = made;
    }
}
/// Fewer points for the same line.
fn slim(v: &[Vec2], off: f32) -> Vec<Vec2> {
    if v.len() < 3 { return v.to_vec(); }
    let (a, z) = (v[0], v[v.len() - 1]);
    let d = z - a;
    let far = |p: Vec2| { let n = d.length(); if n < 1e-5 { (p - a).length() } else { ((p - a).x * d.y - (p - a).y * d.x).abs() / n } };
    let (i, f) = v.iter().enumerate().map(|(i, p)| (i, far(*p))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    if f <= off || i == 0 || i + 1 == v.len() { return vec![a, z]; }
    let mut l = slim(&v[..=i], off);
    l.pop();
    l.extend(slim(&v[i..], off));
    l
}

/// What to do now, on top of the picture. True while the picture is taken by one of these.
pub fn over(ui: &Ui, ed: &mut Editor, c: &egui::Painter, resp: &egui::Response, pic: Rect) -> bool {
    let area = ed.look.area.unwrap_or(pic);
    let say = |text: &str, wide: f32| {
        let g = c.layout_no_wrap(text.into(), bold(12.5), TEXT);
        let r = Rect::from_center_size(pos2(area.center().x, area.top() + 28.0), vec2(g.size().x + 28.0 + wide, 32.0));
        c.rect_filled(r, 16.0, Color32::from_rgba_premultiplied(18, 19, 20, 236));
        c.rect_stroke(r, 16.0, Stroke::new(1.0, HOVER), egui::StrokeKind::Inside);
        c.galley(pos2(r.left() + 14.0, r.center().y - g.size().y * 0.5), g, TEXT);
        r
    };
    if let Some(x) = ed.works.iter().find(|w| w.id() == "follow").map(|w| w.part()) {
        let r = say(&format!("{} {:.0}%", tr("Following…"), x * 100.0), 26.0);
        let at = pos2(r.right() - 18.0, r.center().y);
        let b = ui.interact(Rect::from_center_size(at, Vec2::splat(24.0)), Eid::unique("follow-x"), Sense::click()).on_hover_text(tr("Stop"));
        X.live(c, &b, at, 14.0, false, TEXT);
        if b.clicked() { ed.works.retain(|w| w.id() != "follow"); }
        return false;
    }
    let (q, pressed, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.primary_down()));
    let h = pic.height();
    let to = |q: Pos2| (q - pic.center()) / h;
    if ed.follow.is_some() {
        say(tr("Click the thing to follow. It is followed from this moment on."), 0.0);
        if resp.hovered() && let Some(q) = q {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            let s = h * 0.03 * (pic.width() / h / 1.7778).max(0.5);
            for (w, col) in [(3.6, Color32::from_black_alpha(130)), (1.8, HEAD)] {
                let st = Stroke::new(w, col);
                c.rect_stroke(Rect::from_center_size(q, Vec2::splat(s * 2.0)), 3.0, st, egui::StrokeKind::Middle);
                for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] { c.line_segment([q + d * 3.0, q + d * 8.0], st); }
            }
        }
        if pressed && resp.contains_pointer() && ed.dialog.is_none() && let Some(q) = q { ed.follow_from(to(q)); }
        return true;
    }
    if ed.pen.is_some() {
        say(tr("Draw round what should be seen"), 0.0);
        if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair); }
        let mut pen = ed.pen.take().unwrap();
        if let Some(q) = q {
            if pressed && resp.contains_pointer() && ed.dialog.is_none() { pen.line = vec![to(q)]; }
            else if down && !pen.line.is_empty() && (to(q) - *pen.line.last().unwrap()).length() > 0.002 { pen.line.push(to(q)); }
        }
        let l: Vec<Pos2> = pen.line.iter().map(|v| pic.center() + *v * h).collect();
        if l.len() > 1 { c.add(egui::Shape::closed_line(l.clone(), Stroke::new(3.4, Color32::from_black_alpha(120)))); c.add(egui::Shape::closed_line(l, Stroke::new(1.8, HEAD))); }
        if !down && !pen.line.is_empty() { ed.pen_done(pen); } else { ed.pen = Some(pen); }
        return true;
    }
    false
}
