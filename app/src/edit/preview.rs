//! The picture in the middle, with handles on what is chosen, and the buttons that run it.
use super::*;
use crate::ui::icons::*;
use egui::{Color32, Sense, Stroke, StrokeKind, Ui, Vec2};
use outtake_core::fx::Kind;

const BAR: f32 = 48.0;
enum Pull { Move { base: Arc<Project>, from: Pos2 }, Size { base: Arc<Project>, from: Pos2 }, Turn { base: Arc<Project>, from: Pos2 }, Side { base: Arc<Project>, side: usize, from: Pos2 }, Point { base: Arc<Project>, fx: Id, n: u8 }, /// A part of a mask: 0 to 3 the sides, 4 to 7 the corners, 8 the knob, 9 all of it.
    Mask { base: Arc<Project>, part: u8, from: Pos2 }, Pan(Vec2) }
pub struct View { pub area: Option<Rect>, pic: Rect, pub full: bool, zoom: f32, pan: Vec2, tex: Option<(wgpu::Texture, egui::TextureId)>, last: Option<(usize, T, u32, u32)>, whole: bool, pull: Option<Pull>, bare: Option<(usize, Arc<Project>)>, guides: Vec<(bool, f32)>, slow: u8, beat: Option<Instant>, pace: f32, moved: Instant }
impl View { /// The whole picture in sight again.
    pub fn busy(&self) -> bool { self.pull.is_some() }
    pub fn free(&mut self) { self.pull = None; }
    pub fn back(&mut self) { self.zoom = 0.0; self.pan = Vec2::ZERO; } }
impl Default for View { fn default() -> Self { View { area: None, pic: Rect::NOTHING, full: false, zoom: 0.0, pan: Vec2::ZERO, tex: None, last: None, whole: false, pull: None, bare: None, guides: vec![], slow: 0, beat: None, pace: 0.0, moved: Instant::now() } } }

pub fn show(ui: &mut Ui, ed: &mut Editor, area: Rect, full: bool) {
    let ctx = ui.ctx().clone();
    let round = if full { 12 } else { 0 };
    ui.painter().rect_filled(area, round, if full { Color32::BLACK } else { STAGE });
    let p = ed.p().clone();
    let room = if full { area } else { Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - BAR)).shrink(14.0) };
    ed.look.area = Some(Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - if full { 0.0 } else { BAR })));
    let shape = p.w as f32 / p.h as f32;
    let fit = vec2(room.width().min(room.height() * shape), room.height().min(room.width() / shape)).max(vec2(16.0, 16.0));
    let resp = ui.interact(ed.look.area.unwrap(), Eid::unique("stage"), Sense::click_and_drag());
    // Closer with Ctrl and the wheel.
    let (wheel, m, q) = ctx.input(|i| (i.smooth_scroll_delta(), i.modifiers, i.pointer.latest_pos()));
    if resp.contains_pointer() && wheel.y != 0.0 && !full {
        if m.ctrl { let was = if ed.look.zoom == 0.0 { 1.0 } else { ed.look.zoom }; let now = (was * (wheel.y * 0.004).exp()).clamp(0.2, 12.0); if let Some(q) = q { let c = room.center() + ed.look.pan; ed.look.pan = q - (q - c) * (now / was) - room.center(); } ed.look.zoom = now; } else if ed.look.zoom > 1.0 { ed.look.pan += wheel; }
    }
    if ed.look.zoom != 0.0 && (ed.look.zoom - 1.0).abs() < 0.03 && !m.ctrl { ed.look.zoom = 0.0; }
    if ed.look.zoom == 0.0 { ed.look.pan = Vec2::ZERO; }
    let size = fit * if ed.look.zoom == 0.0 || full { 1.0 } else { ed.look.zoom };
    let pic = Rect::from_center_size(room.center() + if full { Vec2::ZERO } else { ed.look.pan }, size);
    let k = ctx.pixels_per_point();
    let pic = Rect::from_min_size(pos2((pic.left() * k).round() / k, (pic.top() * k).round() / k), vec2((size.x * k).round() / k, (size.y * k).round() / k));
    ed.look.pic = pic;
    // While something is chosen to follow or drawn round, a mask doesn't hide it.
    let open = match (&ed.follow, &ed.pen) { (Some(follow::Bind::Mask(c, _)), _) => Some(*c), (_, Some(n)) => Some(n.clip), _ => None };
    if let Some(id) = open.filter(|i| p.clip(*i).is_some_and(|c| !c.masks.is_empty())) {
        let key = Arc::as_ptr(&p) as usize;
        if ed.look.bare.as_ref().is_none_or(|b| b.0 != key) { let mut q = (*p).clone(); if let Some(c) = q.clip_mut(id) { c.masks.clear(); } ed.look.bare = Some((key, Arc::new(q))); }
        let q = ed.look.bare.as_ref().unwrap().1.clone();
        paint(ed, &q, pic, k);
    } else { ed.look.bare = None; paint(ed, &p, pic, k); }
    let c = ui.painter().with_clip_rect(ed.look.area.unwrap().intersect(ui.clip_rect()));
    if let Some((_, id)) = &ed.look.tex { c.image(*id, pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
    if !full { c.rect_stroke(pic.expand(1.0), 0.0, Stroke::new(1.0, Color32::from_rgb(38, 40, 42)), StrokeKind::Outside); }
    if p.end() == 0 && !full {
        let y = pic.center().y;
        IDEA.paint(&c, pos2(pic.center().x, y - 26.0), 26.0, false, FAINT);
        c.text(pos2(pic.center().x, y + 8.0), Align2::CENTER_CENTER, tr("Your film appears here"), bold(15.0), DIM);
    }
    if !ed.player.playing() || ed.look.pull.is_some() { handles(ui, ed, &c, &resp, m); }
    if full { over(ui, ed, area, &resp); } else { transport(ui, ed, Rect::from_min_max(pos2(area.left(), area.bottom() - BAR), area.max)); }
}
/// Paints the moment, but only when something about it is new.
fn paint(ed: &mut Editor, p: &Arc<Project>, pic: Rect, ppp: f32) {
    let playing = ed.player.playing();
    let l = &mut ed.look;
    // When the card can't keep up the picture gets coarser, never slower.
    if playing {
        if let Some(b) = l.beat { let d = b.elapsed().as_secs_f32(); if d < 0.5 { l.pace = if l.pace == 0.0 { d } else { l.pace * 0.92 + d * 0.08 }; } }
        l.beat = Some(Instant::now());
        let one = 1.0 / (p.fps.f() * ed.speed.abs().max(1.0)) as f32;
        let one = one.max(1.0 / 60.0);
        if l.pace > one * 1.5 && l.slow < 2 { l.slow += 1; l.pace = 0.0; }
    } else if l.slow > 0 || l.beat.is_some() { (l.slow, l.beat, l.pace) = (0, None, 0.0); }
    let shrink = (1u32 << ed.set.coarse.max(l.slow)) as f32;
    let w = (pic.width() * ppp).min(p.w as f32) / shrink;
    let w = (w.round() as u32).clamp(16, 4096);
    let h = ((w as f32 * p.h as f32 / p.w as f32).round() as u32).clamp(16, 4096);
    let now = (Arc::as_ptr(p) as usize, ed.t, w, h);
    let same = l.last == Some(now);
    if same && l.whole && !playing { return; }
    if l.tex.as_ref().is_none_or(|t| t.0.width() != w || t.0.height() != h) {
        if let Some((_, id)) = l.tex.take() { ed.st.drop(id); }
        let t = ed.st.gpu.texture(w, h, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let id = ed.st.show(&t);
        l.tex = Some((t, id));
    }
    ed.feed.ready(p, ed.t, ed.player.rate(), ed.jumped);
    let whole = same && ed.feed.settled();
    // Past the end there is nothing to see: the last picture stays.
    let t = if ed.t > 0 && ed.t == p.end() { ed.t - 1 } else { ed.t };
    let s = ed.comp.paint(p, t, w, h, &mut ed.feed);
    let t = &l.tex.as_ref().unwrap().0;
    ed.comp.show(&s, &t.create_view(&Default::default()), w, h, false);
    (l.last, l.whole) = (Some(now), whole);
}
/// From heights of the picture, counted from its middle, to the screen.
fn screen(pic: Rect, v: Vec2) -> Pos2 { pic.center() + v * pic.height() }
fn quad(ed: &mut Editor, p: &Project, c: &Clip) -> [Pos2; 4] {
    let (w, h) = (p.w.min(1920), (p.w.min(1920) as f32 * p.h as f32 / p.w as f32) as u32);
    let s = ed.comp.frame(p, c, ed.t, w, h.max(1));
    let pic = ed.look.pic;
    s.corners.map(|q| pic.min + vec2(q.x / w as f32 * pic.width(), q.y / h as f32 * pic.height()))
}
fn inside(q: &[Pos2; 4], p: Pos2) -> bool { let mut s = 0; for i in 0..4 { let (a, b) = (q[i], q[(i + 1) % 4]); let c = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x); s += if c >= 0.0 { 1 } else { -1 }; } s == 4 || s == -4 }
/// The topmost clip under a point of the picture.
pub fn hit(ed: &mut Editor, at: Pos2) -> Option<Id> {
    let p = ed.p().clone();
    for t in p.pictures.iter().rev() {
        if !p.plays(t) || t.locked { continue; }
        let Some(i) = t.at(ed.t) else { continue };
        let c = t.clips[i].clone();
        if !c.on || matches!(c.what, What::Adjust) { continue; }
        if inside(&quad(ed, &p, &c), at) { return Some(c.id); }
    }
    None
}
/// The chosen clip that the handles belong to: one that can be seen now.
fn target(ed: &Editor) -> Option<Arc<Clip>> { let p = ed.p(); ed.sel.iter().filter_map(|i| p.clip(*i)).find(|c| !c.is_sound() && !matches!(c.what, What::Adjust) && c.at <= ed.t && ed.t < c.end().max(c.at + 1) && c.on).cloned() }

fn handles(ui: &Ui, ed: &mut Editor, c: &egui::Painter, resp: &egui::Response, m: egui::Modifiers) {
    let ctx = ui.ctx();
    let (q, pressed, down, esc) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.any_down(), i.key_pressed(Key::Escape)));
    let p = ed.p().clone();
    let pic = ed.look.pic;
    let now = target(ed);
    let mut grips: Vec<(Pos2, u8)> = vec![];
    let mut points: Vec<(Pos2, Id, u8)> = vec![];
    if ed.look.pull.is_none() && follow::over(ui, ed, c, resp, pic) { return; }
    if let Some((on, id)) = ed.mask && let Some(k) = ed.p().clip(on).cloned() && k.at <= ed.t && ed.t < k.end() && let Some(m) = k.masks.iter().find(|m| m.id == id).cloned() { return mask(ui, ed, c, resp, &k, &m); }
    if let Some(k) = &now {
        let z = quad(ed, &p, k);
        let mid = |a: Pos2, b: Pos2| a + (b - a) * 0.5;
        for (i, z) in z.iter().enumerate() { grips.push((*z, i as u8)); }
        let sides = !matches!(k.what, What::Text(_) | What::Keys { .. });
        if sides && z[0].distance(z[1]) > 60.0 && z[1].distance(z[2]) > 60.0 { for i in 0..4 { grips.push((mid(z[i], z[(i + 1) % 4]), 10 + i as u8)); } }
        let up = mid(z[0], z[1]) - mid(z[3], z[2]);
        let up = if up.length() > 1.0 { up.normalized() } else { vec2(0.0, -1.0) };
        let mut knob = mid(z[0], z[1]) + up * 24.0;
        let area = ed.look.area.unwrap();
        if !area.shrink(8.0).contains(knob) { knob = mid(z[0], z[1]) - up * 24.0; }
        // Places that an effect uses.
        for f in &k.fx { if !f.on { continue; } if let Some(d) = fx::effect(&f.kind) { for (n, x) in d.params.iter().enumerate() { if x.kind == Kind::Point && let (Some(a), Some(b)) = (f.p.get(n), f.p.get(n + 1)) { let l = ed.t - k.at; points.push((pic.min + vec2(a.at(l) * pic.width(), b.at(l) * pic.height()), f.id, n as u8)); } } } }
        let line = Stroke::new(1.6, ON);
        let shade = Stroke::new(3.2, Color32::from_black_alpha(90));
        let loop_: Vec<Pos2> = z.iter().copied().chain([z[0]]).collect();
        c.add(egui::Shape::line(loop_.clone(), shade));
        c.add(egui::Shape::line(loop_, line));
        c.line_segment([mid(z[0], z[1]), knob], line);
        grips.push((knob, 20));
        let near = q.map(|q| grips.iter().filter(|g| g.0.distance(q) < 11.0).min_by(|a, b| a.0.distance(q).total_cmp(&b.0.distance(q))).map(|g| g.1)).flatten();
        for (g, n) in &grips {
            let hot = near == Some(*n) && ed.look.pull.is_none();
            match n { 0..=9 => { let r = Rect::from_center_size(*g, Vec2::splat(if hot { 12.0 } else { 9.5 })); c.rect(r, 3.0, ON, Stroke::new(1.0, Color32::from_black_alpha(130)), StrokeKind::Outside); } 10..=19 => { let a = (z[(*n as usize - 10 + 1) % 4] - z[*n as usize - 10]).normalized() * if hot { 11.0 } else { 8.0 }; c.line_segment([*g - a, *g + a], Stroke::new(6.0, Color32::from_black_alpha(130))); c.line_segment([*g - a, *g + a], Stroke::new(4.0, ON)); } _ => { c.circle(*g, if hot { 10.0 } else { 8.5 }, ON, Stroke::new(1.0, Color32::from_black_alpha(130))); ROTATE.paint(c, *g, 11.0, true, ON_TEXT); } }
        }
        for (g, ..) in &points { c.circle_stroke(*g, 9.0, Stroke::new(3.4, Color32::from_black_alpha(120))); c.circle_stroke(*g, 9.0, Stroke::new(1.8, HEAD)); c.circle_filled(*g, 2.4, HEAD); }
        if near.is_some() && resp.hovered() { ctx.set_cursor_icon(match near.unwrap() { 0 | 2 => egui::CursorIcon::ResizeNwSe, 1 | 3 => egui::CursorIcon::ResizeNeSw, 10 | 12 => egui::CursorIcon::ResizeVertical, 11 | 13 => egui::CursorIcon::ResizeHorizontal, _ => egui::CursorIcon::Grab }); }
    }
    let Some(q) = q else { return };
    if pressed && resp.contains_pointer() && ed.dialog.is_none() {
        let near = grips.iter().filter(|g| g.0.distance(q) < 11.0).min_by(|a, b| a.0.distance(q).total_cmp(&b.0.distance(q))).map(|g| g.1);
        let point = points.iter().find(|x| x.0.distance(q) < 12.0).copied();
        let base = p.clone();
        if let Some((_, fx, n)) = point { ed.look.pull = Some(Pull::Point { base, fx, n }); }
        else if let Some(n) = near { ed.look.pull = Some(match n { 0..=9 => Pull::Size { base, from: q }, 10..=19 => Pull::Side { base, side: n as usize - 10, from: q }, _ => Pull::Turn { base, from: q } }); }
        else if let Some(id) = { let on = now.as_ref().is_some_and(|k| { let z = quad(ed, &p, k); inside(&z, q) }); let top = hit(ed, q); if on && !m.shift && (m.ctrl || top.is_none() || now.as_ref().map(|k| k.id) == top) { now.as_ref().map(|k| k.id) } else { top } } {
            if m.shift { if !ed.sel.contains(&id) { ed.sel.push(id); } } else if !ed.sel.contains(&id) || ed.sel.first() != Some(&id) { ed.choose(id, false); }
            ed.look.pull = Some(Pull::Move { base, from: q });
        } else { ed.sel.clear(); ed.spot = Spot::None; }
    }
    if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle)) && resp.contains_pointer() { ed.look.pull = Some(Pull::Pan(ed.look.pan)); }
    if resp.double_clicked() { if let Some(id) = hit(ed, q) && matches!(p.clip(id).map(|c| &c.what), Some(What::Text(_))) { ed.focus_text = true; } }
    let Some(pull) = ed.look.pull.take() else { return };
    ed.look.guides.clear();
    if esc { if let Pull::Move { base, .. } | Pull::Size { base, .. } | Pull::Turn { base, .. } | Pull::Side { base, .. } | Pull::Point { base, .. } | Pull::Mask { base, .. } = pull { ed.preview((*base).clone()); } return; }
    let h = pic.height();
    let mut name = "";
    let sel: Vec<Id> = ed.sel.clone();
    if sel.is_empty() && !matches!(pull, Pull::Pan(_)) { return; }
    let t = ed.t;
    match &pull {
        Pull::Pan(was) => { let d = ctx.input(|i| i.pointer.press_origin()).map_or(Vec2::ZERO, |o| q - o); if ed.look.zoom != 0.0 { ed.look.pan = *was + d; } }
        Pull::Move { base, from } => {
            name = tr("Move");
            let mut d = (q - *from) / h;
            if (q - *from).length() < 3.0 { d = Vec2::ZERO; } else if m.shift { if d.x.abs() > d.y.abs() { d.y = 0.0 } else { d.x = 0.0 } }
            let mut new = (**base).clone();
            if d != Vec2::ZERO {
                // The middle and the edges of the picture hold on to what comes near.
                if let Some(k) = base.clip(sel[0]).filter(|_| ed.set.snap != m.ctrl) {
                    let k = (**k).clone();
                    let z = quad(ed, base, &k);
                    let wide = pic.width() / h * 0.5;
                    let v: Vec<Vec2> = z.iter().map(|q| (*q - pic.center()) / h + d).collect();
                    let (x0, x1) = (v.iter().map(|v| v.x).fold(f32::MAX, f32::min), v.iter().map(|v| v.x).fold(f32::MIN, f32::max));
                    let (y0, y1) = (v.iter().map(|v| v.y).fold(f32::MAX, f32::min), v.iter().map(|v| v.y).fold(f32::MIN, f32::max));
                    let near = 8.0 / h;
                    let best = |v: [(f32, f32); 3]| v.into_iter().map(|(at, to)| (to - at, to)).filter(|e| e.0.abs() < near).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
                    if d.x != 0.0 && let Some((e, g)) = best([((x0 + x1) * 0.5, 0.0), (x0, -wide), (x1, wide)]) { d.x += e; ed.look.guides.push((true, g)); }
                    if d.y != 0.0 && let Some((e, g)) = best([((y0 + y1) * 0.5, 0.0), (y0, -0.5), (y1, 0.5)]) { d.y += e; ed.look.guides.push((false, g)); }
                }
                for id in &sel { if let Some(c) = new.clip_mut(*id) && !c.is_sound() { let l = t - c.at; let (x, y) = (c.place.x.at(l), c.place.y.at(l)); c.place.x.set(l, x + d.x); c.place.y.set(l, y + d.y); } }
            }
            ed.preview(new);
        }
        Pull::Mask { .. } => {}
        Pull::Size { base, from } => {
            name = tr("Size");
            let Some(k) = base.clip(sel[0]) else { return };
            let l = t - k.at;
            let mid = screen(pic, vec2(k.place.x.at(l), k.place.y.at(l)));
            let f = (q.distance(mid) / from.distance(mid).max(4.0)).clamp(0.01, 100.0);
            let mut new = (**base).clone();
            for id in &sel { if let Some(c) = new.clip_mut(*id) && !c.is_sound() { let l = t - c.at; let v = c.place.size.at(l); let mut n = (v * f).clamp(0.01, 50.0); if !m.ctrl && (n - 1.0).abs() < 0.02 { n = 1.0; } c.place.size.set(l, n); } }
            ed.preview(new);
        }
        Pull::Turn { base, from } => {
            name = tr("Turn");
            let Some(k) = base.clip(sel[0]) else { return };
            let l = t - k.at;
            let mid = screen(pic, vec2(k.place.x.at(l), k.place.y.at(l)));
            let d = ((q - mid).angle() - (*from - mid).angle()).to_degrees();
            let d = (d + 540.0).rem_euclid(360.0) - 180.0;
            let mut new = (**base).clone();
            if let Some(c) = new.clip_mut(sel[0]) { let mut v = c.place.turn.at(l) + d; let near = (v / 45.0).round() * 45.0; if !m.ctrl && (v - near).abs() < 4.0 { v = near; } c.place.turn.set(l, (v * 10.0).round() / 10.0); }
            ed.preview(new);
        }
        Pull::Side { base, side, from } => {
            let Some(k) = base.clip(sel[0]).cloned() else { return };
            let l = t - k.at;
            let z = quad(ed, base, &k);
            // How far along the side's own direction, in shares of the clip's picture.
            let across = [z[0] - z[3], z[1] - z[0], z[2] - z[1], z[0] - z[1]][*side];
            let len = across.length().max(1.0);
            let d = (q - *from).dot(across / len);
            let mut new = (**base).clone();
            if let Some(c) = new.clip_mut(sel[0]) {
                if let What::Shape(s) = &mut c.what { name = tr("Size"); let a = if side % 2 == 0 { &mut s.h } else { &mut s.w }; let v = a.at(l) * (1.0 + 2.0 * d / len).max(0.02); a.set(l, v.clamp(0.005, 6.0)); }
                else { name = tr("Crop"); let i = &mut c.place; let (a, o) = match side { 0 => (&mut i.top, i.bottom.at(l)), 1 => (&mut i.right, i.left.at(l)), 2 => (&mut i.bottom, i.top.at(l)), _ => (&mut i.left, i.right.at(l)) }; let v = (a.at(l) - d / len).clamp(0.0, 0.98 - o); a.set(l, v); }
            }
            ed.preview(new);
        }
        Pull::Point { base, fx, n } => { name = tr("Place of the effect"); let v = (q - pic.min) / pic.size(); let mut new = (**base).clone(); if let Some(c) = sel.first().and_then(|i| new.clip_mut(*i)) { let l = t - c.at; if let Some(f) = c.fx.iter_mut().find(|f| f.id == *fx) { f.p[*n as usize].set(l, v.x.clamp(0.0, 1.0)); f.p[*n as usize + 1].set(l, v.y.clamp(0.0, 1.0)); } } ed.preview(new); }
    }
    for (up, at) in &ed.look.guides { let s = Stroke::new(1.2, HEAD); if *up { c.vline(pic.center().x + at * h, pic.y_range(), s); } else { c.hline(pic.x_range(), pic.center().y + at * h, s); } }
    if down { ed.look.pull = Some(pull); ctx.request_repaint(); return; }
    ed.look.guides.clear();
    if let Pull::Move { base, .. } | Pull::Size { base, .. } | Pull::Turn { base, .. } | Pull::Side { base, .. } | Pull::Point { base, .. } = pull { ed.settle(name, base); }
}

/// The handles of a mask, right on the picture.
fn mask(ui: &Ui, ed: &mut Editor, c: &egui::Painter, resp: &egui::Response, k: &Clip, m: &Mask) {
    let ctx = ui.ctx();
    let (q, pressed, down, esc, keys) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.any_down(), i.key_pressed(Key::Escape), i.modifiers));
    let (pic, l) = (ed.look.pic, ed.t - k.at);
    let h = pic.height();
    let s = follow::seat(k, m, l);
    let rot = egui::emath::Rot2::from_angle(s.angle);
    let mid = pic.center() + s.mid * h;
    let to = |v: Vec2| mid + rot * v * h;
    let hw = s.half;
    let line = |v: Vec<Pos2>, closed: bool| for (w, col) in [(3.4, Color32::from_black_alpha(110)), (1.7, HEAD)] { let st = Stroke::new(w, col); c.add(if closed { egui::Shape::closed_line(v.clone(), st) } else { egui::Shape::line(v.clone(), st) }); };
    let half = m.kind == MaskKind::Half;
    match m.kind {
        MaskKind::Half => { let far = 4.0; line(vec![to(vec2(-far, 0.0)), to(vec2(far, 0.0))], false); }
        MaskKind::Oval => line((0..64).map(|i| { let a = i as f32 / 64.0 * std::f32::consts::TAU; to(vec2(a.cos() * hw.x, a.sin() * hw.y)) }).collect(), true),
        MaskKind::Pen => line(m.points.iter().map(|p| to(vec2(p[0], p[1]) * hw * 2.0)).collect(), true),
        MaskKind::Box => line([(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|(x, y)| to(vec2(x * hw.x, y * hw.y))).collect(), true),
    }
    if matches!(m.kind, MaskKind::Oval | MaskKind::Pen) { let v: Vec<Pos2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].iter().map(|(x, y)| to(vec2(x * hw.x, y * hw.y))).collect(); c.extend(egui::Shape::dashed_line(&v, Stroke::new(1.0, HEAD.gamma_multiply(0.55)), 4.0, 4.0)); }
    let up = rot * vec2(0.0, -1.0);
    let mut knob = if half { mid + up * 34.0 } else { to(vec2(0.0, -hw.y)) + up * 24.0 };
    if !ed.look.area.is_some_and(|a| a.shrink(8.0).contains(knob)) { knob = if half { mid - up * 34.0 } else { to(vec2(0.0, hw.y)) - up * 24.0 }; }
    let mut grips: Vec<(Pos2, u8)> = vec![(knob, 8)];
    if !half {
        for (i, (x, y)) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)].into_iter().enumerate() { if (if x == 0.0 { hw.x } else { hw.y }) * h > 26.0 { grips.push((to(vec2(x * hw.x, y * hw.y)), i as u8)); } }
        for (i, (x, y)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].into_iter().enumerate() { grips.push((to(vec2(x * hw.x, y * hw.y)), 4 + i as u8)); }
    }
    let near = q.and_then(|q| grips.iter().filter(|g| g.0.distance(q) < 11.0).min_by(|a, b| a.0.distance(q).total_cmp(&b.0.distance(q))).map(|g| g.1));
    let shade = Stroke::new(1.0, Color32::from_black_alpha(140));
    c.line_segment([if half { mid } else if knob.distance(to(vec2(0.0, -hw.y))) < 30.0 { to(vec2(0.0, -hw.y)) } else { to(vec2(0.0, hw.y)) }, knob], Stroke::new(1.4, HEAD));
    for (g, n) in &grips { let r = if near == Some(*n) && ed.look.pull.is_none() { 6.0 } else { 4.8 }; if *n < 4 || *n == 8 { c.circle(*g, r, HEAD, shade); } else { c.rect(Rect::from_center_size(*g, Vec2::splat(r * 2.0)), 3.0, HEAD, shade, StrokeKind::Outside); } }
    c.circle(mid, 3.0, HEAD, shade);
    let Some(q) = q else { return };
    let v = egui::emath::Rot2::from_angle(-s.angle) * (q - mid) / h;
    let within = if half { v.y.abs() * h < 14.0 } else { v.x.abs() <= hw.x && v.y.abs() <= hw.y };
    if resp.hovered() { if near.is_some() { ctx.set_cursor_icon(egui::CursorIcon::PointingHand); } else if within { ctx.set_cursor_icon(egui::CursorIcon::Move); } }
    if pressed && resp.contains_pointer() && ed.dialog.is_none() {
        if near.is_some() || within { ed.look.pull = Some(Pull::Mask { base: ed.p().clone(), part: near.unwrap_or(9), from: q }); } else { ed.mask = None; ctx.request_repaint(); }
    }
    let Some(Pull::Mask { base, part, from }) = ed.look.pull.take() else { return };
    if esc { ed.preview((*base).clone()); return; }
    let mut new = (*base).clone();
    if let Some(was) = base.clip(k.id) && let Some(w) = was.masks.iter().find(|x| x.id == m.id) && (q - from).length() >= 2.0 {
        let s = follow::seat(was, w, l);
        let (rot, back) = (egui::emath::Rot2::from_angle(s.angle), egui::emath::Rot2::from_angle(-s.angle));
        let mid = pic.center() + s.mid * h;
        let v = back * (q - mid) / h;
        if let Some(x) = new.clip_mut(k.id).and_then(|c| c.masks.iter_mut().find(|x| x.id == m.id)) {
            match part {
                9 => { let mut d = (q - from) / h; if keys.shift { if d.x.abs() > d.y.abs() { d.y = 0.0 } else { d.x = 0.0 } } let n = s.home(s.mid + d); x.x.set(l, n.x); x.y.set(l, n.y); }
                8 => { let a = (q - mid).angle() - (from - mid).angle(); let mut t = w.turn.at(l) + (a.to_degrees() + 540.0).rem_euclid(360.0) - 180.0; let near = (t / 45.0).round() * 45.0; if !keys.ctrl && (t - near).abs() < 4.0 { t = near; } x.turn.set(l, (t * 10.0).round() / 10.0); }
                // A side or a corner; what lies opposite stays where it is, unless Ctrl holds the middle.
                _ => {
                    let (sx, sy): (f32, f32) = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][part as usize];
                    let mut z = s.half;
                    let mut at = Vec2::ZERO;
                    let one = |s: f32, v: f32, half: f32| if s == 0.0 { (half, 0.0) } else if keys.ctrl { ((v * s).max(0.003), 0.0) } else { let n = ((v * s + half) * 0.5).max(0.003); (n, (n - half) * s) };
                    (z.x, at.x) = one(sx, v.x, s.half.x);
                    (z.y, at.y) = one(sy, v.y, s.half.y);
                    if keys.shift && sx != 0.0 && sy != 0.0 { let f = (z.x / s.half.x.max(1e-4)).max(z.y / s.half.y.max(1e-4)); z = s.half * f; if !keys.ctrl { at = vec2((z.x - s.half.x) * sx, (z.y - s.half.y) * sy); } }
                    let n = s.home(s.mid + rot * at);
                    let z = s.size(z);
                    x.x.set(l, n.x); x.y.set(l, n.y);
                    if sx != 0.0 { x.w.set(l, z.x); }
                    if sy != 0.0 { x.h.set(l, z.y); }
                }
            }
        }
    }
    ed.preview(new);
    if down { ed.look.pull = Some(Pull::Mask { base, part, from }); ctx.request_repaint(); } else { ed.settle(tr("Mask"), base); }
}

/// The large button in the middle: the triangle becomes two bars.
fn play(ui: &mut Ui, ed: &mut Editor, size: f32) {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let on = ed.player.playing();
    let k = motion::soft(motion::ease(ui.ctx(), resp.id.with("k"), on, 0.16));
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    let c = r.center();
    ui.painter().circle_filled(c, size * 0.5 * (0.94 + 0.06 * h) - if resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, ON.lerp_to_gamma(Color32::WHITE, h));
    let s = size * 0.2;
    let l = |a: Vec2, b: Vec2| c + (a + (b - a) * k) * s;
    // Left and right half: together a triangle, apart two bars.
    for v in [[(vec2(-0.8, -1.1), vec2(-1.0, -1.05)), (vec2(0.25, -0.5), vec2(-0.28, -1.05)), (vec2(0.25, 0.5), vec2(-0.28, 1.05)), (vec2(-0.8, 1.1), vec2(-1.0, 1.05))], [(vec2(0.2, -0.53), vec2(0.28, -1.05)), (vec2(1.15, 0.0), vec2(1.0, -1.05)), (vec2(1.15, 0.0), vec2(1.0, 1.05)), (vec2(0.2, 0.53), vec2(0.28, 1.05))]] { ui.painter().add(egui::Shape::convex_polygon(v.iter().map(|(a, b)| l(*a, *b)).collect(), ON_TEXT, Stroke::new(1.0, ON_TEXT))); }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, if on { tr("Pause") } else { tr("Play") }));
    if resp.on_hover_text(tr("Space")).clicked() { ed.play(1.0); }
}
// Reserve real, non-overlapping rectangles for the three transport groups.
#[derive(Debug)]
struct TransportLayout { time: Option<Rect>, middle: Rect, right: Rect, compact: bool, tiny: bool }
fn transport_layout(area: Rect, time_width: f32, chip_width: f32) -> TransportLayout {
    let compact = area.width() < 520.0;
    let inset = if compact { 8.0 } else { 10.0 };
    let gap = 8.0;
    let right_width = 3.0 * if compact { 26.0 } else { 30.0 } + chip_width + 6.0;
    // Compact controls occupy 136 logical pixels. An unusually tiny preview has
    // one menu with the secondary actions, but play/pause remains prominent.
    let tiny = area.width() < 136.0 + right_width + 2.0 * inset + gap;
    let middle_width = if tiny { 38.0 } else if compact { 136.0 } else { 196.0 };
    let right_width = if tiny { 30.0 } else { right_width };
    let left = area.left() + inset;
    let right = area.right() - inset;
    let right_rect = Rect::from_min_max(pos2((right - right_width).max(left), area.top()), pos2(right.max(left), area.bottom()));
    let show_time = !compact && !tiny && left + time_width + gap + middle_width + gap <= right_rect.left();
    let time = show_time.then(|| Rect::from_min_size(pos2(left, area.top()), vec2(time_width, area.height())));
    let middle_left = left + if show_time { time_width + gap } else { 0.0 };
    let middle_right = (right_rect.left() - gap).max(middle_left);
    let w = middle_width.min(middle_right - middle_left);
    let preferred = if compact { (middle_left + middle_right) * 0.5 } else { area.center().x };
    let center = preferred.clamp(middle_left + w * 0.5, middle_right - w * 0.5);
    let middle = Rect::from_center_size(pos2(center, area.center().y), vec2(w, area.height()));
    TransportLayout { time, middle, right: right_rect, compact, tiny }
}
fn transport(ui: &mut Ui, ed: &mut Editor, area: Rect) {
    let p = ed.p().clone();
    let now = clock(ed.t, p.fps);
    let end = format!("/  {}", clock(p.end(), p.fps));
    let label = if ed.look.zoom == 0.0 { tr("Fit").to_string() } else { format!("{:.0}%", ed.look.zoom * 100.0) };
    let time_width = ui.painter().layout_no_wrap(now.clone(), bold(13.0), TEXT).size().x
        + ui.painter().layout_no_wrap(end.clone(), font(13.0), FAINT).size().x + 12.0;
    let chip_width = ui.painter().layout_no_wrap(label.clone(), bold(12.0), TEXT).size().x + 30.0;
    let l = transport_layout(area, time_width, chip_width);
    if let Some(r) = l.time {
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("time").max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
        u.set_clip_rect(r.intersect(area));
        u.label(egui::RichText::new(now).font(bold(13.0)));
        u.label(egui::RichText::new(end).font(font(13.0)).color(FAINT));
    }
    let mut m = ui.new_child(egui::UiBuilder::new().id_salt("mid").max_rect(l.middle).layout(egui::Layout::left_to_right(egui::Align::Center)));
    m.set_clip_rect(l.middle.intersect(area));
    m.spacing_mut().item_spacing.x = if l.compact { 2.0 } else { 4.0 };
    let size = if l.compact { 24.0 } else { 32.0 };
    if !l.tiny {
        if tool(&mut m, SKIP_BACK, false, size, &format!("{}\n↑", tr("To the cut before"))).clicked() { ed.hop(false); }
        if tool(&mut m, STEP_BACK, false, size, &format!("{}\n←", tr("One picture back"))).clicked() { ed.step(-1); }
        if !l.compact { m.add_space(4.0); }
    }
    play(&mut m, ed, if l.tiny { l.middle.width().min(38.0).max(16.0) } else if l.compact { 32.0 } else { 38.0 });
    if !l.tiny {
        if !l.compact { m.add_space(4.0); }
        if tool(&mut m, STEP_FORWARD, false, size, &format!("{}\n→", tr("One picture on"))).clicked() { ed.step(1); }
        if tool(&mut m, SKIP_FORWARD, false, size, &format!("{}\n↓", tr("To the next cut"))).clicked() { ed.hop(true); }
    }
    let mut r = ui.new_child(egui::UiBuilder::new().id_salt("right").max_rect(l.right).layout(egui::Layout::right_to_left(egui::Align::Center)));
    r.set_clip_rect(l.right.intersect(area));
    r.spacing_mut().item_spacing.x = 2.0;
    if l.tiny {
        let more = tool(&mut r, DOTS, false, 30.0, tr("More preview controls"));
        popup(&more, 260.0, |ui| {
            egui::ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
            for (i, icon, text, key) in [(0, SKIP_BACK, "To the cut before", "↑"), (1, STEP_BACK, "One picture back", "←"), (2, STEP_FORWARD, "One picture on", "→"), (3, SKIP_FORWARD, "To the next cut", "↓")] {
                if item(ui, Some(icon), tr(text), key).clicked() { match i { 0 => ed.hop(false), 1 => ed.step(-1), 2 => ed.step(1), _ => ed.hop(true) }; ui.close(); }
            }
            rule(ui);
            if item(ui, Some(FULL), tr("Fill the window"), "F").clicked() { ed.look.full = true; ui.close(); }
            if item_on(ui, Some(REPEAT), tr("Start over at the end"), "", ed.loops).clicked() { ed.loops = !ed.loops; }
            zoom_options(ui, ed);
            loudness_options(ui, ed);
            });
        });
        return;
    }
    let size = if l.compact { 26.0 } else { 30.0 };
    if tool(&mut r, FULL, false, size, &format!("{}\nF", tr("Fill the window"))).clicked() { ed.look.full = true; }
    let b = chip(&mut r, &label);
    popup(&b, 200.0, |ui| zoom_options(ui, ed));
    if tool(&mut r, REPEAT, ed.loops, size, tr("Start over at the end")).clicked() { ed.loops = !ed.loops; }
    let v = if ed.set.mute || ed.set.volume == 0.0 { MUTE } else if ed.set.volume < 0.5 { VOLUME_LOW } else { VOLUME };
    let b = tool(&mut r, v, false, size, tr("Loudness here, not in the film"));
    popup(&b, 200.0, |ui| loudness_options(ui, ed));
    if !l.compact && ed.look.slow > 0 && ed.player.playing() {
        let g = ui.painter().layout_no_wrap(tr("lighter preview").into(), font(11.0), FAINT);
        let free = l.right.left() - l.middle.right();
        if free >= g.size().x + 12.0 { ui.painter().galley(pos2(l.right.left() - g.size().x - 5.0, area.center().y - g.size().y * 0.5), g, FAINT); }
    }
}
fn zoom_options(ui: &mut Ui, ed: &mut Editor) {
    ui.spacing_mut().item_spacing.y = 1.0;
    for z in [0.0f32, 0.5, 1.0, 2.0, 4.0] { if item_on(ui, None, &if z == 0.0 { tr("Fit").to_string() } else { format!("{:.0}%", z * 100.0) }, "", ed.look.zoom == z).clicked() { ed.look.zoom = if z == 1.0 { 1.0001 } else { z }; ed.look.pan = Vec2::ZERO; ui.close(); } }
    rule(ui);
    note(ui, tr("Sharpness of the preview"));
    let mut c = ed.set.coarse;
    if pick(ui, &mut c, &[(0, tr("Full")), (1, "1/2"), (2, "1/4")], 200.0) { ed.set.coarse = c; }
}
fn loudness_options(ui: &mut Ui, ed: &mut Editor) {
    let mut v = ed.set.volume;
    if slide(ui, &mut v, Slide { name: tr("Loudness"), min: 0.0, max: 1.0, curve: false, show: &percent }, 200.0).changed() { ed.set.volume = v; ed.set.mute = false; ed.player.loud(v, false); }
    if toggle(ui, &mut ed.set.mute, tr("Silent")).changed() { ed.player.loud(ed.set.volume, ed.set.mute); }
    toggle(ui, &mut ed.set.taste, tr("Sound while the playhead is pulled"));
}
#[cfg(test)]
mod transport_tests {
    use super::*;
    #[test] fn controls_never_intersect_at_narrow_or_wide_sizes() {
        for w in [120., 220., 280., 320., 344., 500., 520., 600., 784., 1100., 1800.] {
            for chip in [45., 65., 90.] {
                let area=Rect::from_min_size(Pos2::ZERO,vec2(w,48.0));
                let l=transport_layout(area,155.,chip);
                assert!(l.middle.right() <= l.right.left() && l.middle.left() >= area.left() && l.right.right() <= area.right(), "{w}: {l:?}");
                if let Some(t)=l.time { assert!(t.right() <= l.middle.left(), "{w}: {l:?}"); }
                if l.compact && !l.tiny { assert!(l.middle.width() >= 136.0); }
            }
        }
    }
}
pub fn chip(ui: &mut Ui, s: &str) -> egui::Response {
    let g = ui.painter().layout_no_wrap(s.into(), bold(12.0), TEXT);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 30.0, 26.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(r, 8.0, RAISED.lerp_to_gamma(HOVER, h));
    ui.painter().galley(pos2(r.left() + 10.0, r.center().y - g.size().y * 0.5), g, TEXT);
    DOWN.live(ui.painter(), &resp, pos2(r.right() - 12.0, r.center().y), 12.0, false, DIM);
    resp
}
/// While the picture fills the window the controls come when the mouse moves and go when it rests.
fn over(ui: &mut Ui, ed: &mut Editor, area: Rect, resp: &egui::Response) {
    let ctx = ui.ctx().clone();
    if ctx.input(|i| i.pointer.is_moving()) { ed.look.moved = Instant::now(); }
    let on = ed.look.moved.elapsed().as_secs_f32() < 2.0 || !ed.player.playing();
    let k = motion::ease(&ctx, Eid::unique("over"), on, 0.2);
    if on { ctx.request_repaint_after(Duration::from_millis(300)); } else { ctx.set_cursor_icon(egui::CursorIcon::None); }
    if resp.clicked() { ed.play(1.0); }
    if k <= 0.0 { return; }
    let r = Rect::from_min_size(pos2(area.center().x - 330.0, area.bottom() - 70.0 + 16.0 * (1.0 - k)), vec2(660.0, 52.0)).intersect(area.shrink(10.0));
    let mut u = ui.new_child(egui::UiBuilder::new().id_salt("over").max_rect(r));
    u.set_opacity(k);
    u.painter().rect_filled(r, 16.0, PANEL.gamma_multiply(0.94));
    let _ = u.interact(r, Eid::unique("over-back"), Sense::click());
    let mut v = u.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(12.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    play(&mut v, ed, 34.0);
    let p = ed.p().clone();
    v.label(egui::RichText::new(clock(ed.t, p.fps)).font(bold(12.5)));
    let (b, s) = v.allocate_exact_size(vec2((v.available_width() - 46.0).max(20.0), 30.0), Sense::click_and_drag());
    let end = p.end().max(1);
    let f = (ed.t as f64 / end as f64).clamp(0.0, 1.0) as f32;
    v.painter().rect_filled(Rect::from_center_size(b.center(), vec2(b.width(), 4.0)), 2.0, HOVER);
    v.painter().rect_filled(Rect::from_min_max(pos2(b.left(), b.center().y - 2.0), pos2(b.left() + b.width() * f, b.center().y + 2.0)), 2.0, HEAD);
    v.painter().circle_filled(pos2(b.left() + b.width() * f, b.center().y), 6.0, HEAD);
    if (s.dragged() || s.clicked()) && let Some(q) = s.interact_pointer_pos() { let t = (((q.x - b.left()) / b.width()).clamp(0.0, 1.0) as f64 * end as f64) as T; if ed.player.playing() { ed.go(t) } else { ed.scrub(t) } }
    if tool(&mut v, UNFULL, false, 30.0, "").clicked() { ed.look.full = false; }
}
