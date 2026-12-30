//! The timeline: tracks, clips, and everything the mouse does to them.
use super::*;
use crate::ui::icons::*;
use egui::{Color32, Painter, Sense, Stroke, StrokeKind, Ui, Vec2};
use library::{Thing, shorten, wave};
use outtake_engine::strips::Spot as Place;

const HEADS: f32 = 148.0;
const TOOLS: f32 = 42.0;
const RULER: f32 = 26.0;
const GAP: f32 = 3.0;
/// Space between pictures and sounds.
const SPLIT: f32 = 10.0;

#[derive(Clone, Copy)]
struct Row { track: Id, sound: bool, y: f32, h: f32 }
#[derive(Clone, Copy, PartialEq, Debug)]
enum How { Trim, Ripple, Roll(Id) }
enum Drag {
    Head, Pan { left: f64, scroll: f32, from: Pos2 },
    Move { base: Arc<Project>, ids: Vec<Id>, lead: Id, grab: T, row: usize, copy: bool },
    Edge { base: Arc<Project>, ids: Vec<Id>, lead: Id, left: bool, how: How },
    Slip { base: Arc<Project>, ids: Vec<Id>, from: T },
    Fade { base: Arc<Project>, id: Id, out: bool },
    Gain { base: Arc<Project>, id: Id, y: f32, was: f32 },
    Keys { base: Arc<Project>, keys: Vec<(Id, T)>, lead: (Id, T) },
    Cut { base: Arc<Project>, id: Id, right: bool },
    Box { from: (T, f32), before: Vec<Id> },
    Mark { base: Arc<Project>, i: usize },
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit { None, Row(Id), Body(Id), Left(Id), Right(Id), FadeIn(Id), FadeOut(Id), Gain(Id), Key(Id, T), Cut(Id), CutEdge(Id, bool), Mark(usize) }
pub struct Line {
    pub left: f64, /// Pixels in a second.
    pub scale: f64, goal: f64, anchor: Option<(f64, f32)>, pub fit: bool, scroll: f32, pub drop: Option<(T, Option<Id>)>, pub drop_on: Option<(T, Option<Id>, Option<Id>)>, drag: Option<Drag>, lanes: Rect, rows: Vec<Row>, glide: HashMap<Id, (f64, f64, f32)>, snap: Option<T>, high: f32,
}
impl Default for Line { fn default() -> Self { Line { left: 0.0, scale: 90.0, goal: 90.0, anchor: None, fit: true, scroll: 0.0, drop: None, drop_on: None, drag: None, lanes: Rect::NOTHING, rows: vec![], glide: HashMap::new(), snap: None, high: 0.0 } } }
impl Line {
    pub fn zoom_by(&mut self, k: f64) { self.goal = (self.goal * k).clamp(0.2, 6000.0); }
    fn x(&self, t: T) -> f32 { self.lanes.left() + ((t as f64 - self.left) / SEC as f64 * self.scale) as f32 }
    fn xf(&self, t: f64) -> f32 { self.lanes.left() + ((t - self.left) / SEC as f64 * self.scale) as f32 }
    fn t(&self, x: f32) -> T { (self.left + (x - self.lanes.left()) as f64 / self.scale * SEC as f64) as T }
    fn px(&self, px: f32) -> T { (px as f64 / self.scale * SEC as f64) as T }
    fn row_at(&self, y: f32) -> Option<usize> { let y = y - self.lanes.top() + self.scroll; self.rows.iter().position(|r| y >= r.y - GAP * 0.5 && y < r.y + r.h + GAP * 0.5) }
    fn row_rect(&self, i: usize) -> Rect { let r = self.rows[i]; Rect::from_min_size(pos2(self.lanes.left(), self.lanes.top() + r.y - self.scroll), vec2(self.lanes.width(), r.h)) }
    /// The time and track under a point.
    pub fn place(&self, p: Pos2) -> Option<(T, Option<Id>)> { self.lanes.contains(p).then(|| (self.t(p.x).max(0), self.row_at(p.y).map(|i| self.rows[i].track))) }
    /// No button is down any more, whatever became of the drag.
    pub fn free(&mut self) { self.drag = None; }
    pub fn busy(&self) -> bool { self.drag.is_some() }
}
fn rows(p: &Project, set: &Settings) -> (Vec<Row>, f32) {
    let mut y = 6.0;
    let mut v = vec![];
    let tall = |id: Id, sound: bool| { let k = set.tall.iter().find(|t| t.0 == id).map_or(1, |t| t.1); match (k, sound) { (0, _) => 28.0, (1, false) => 60.0, (1, true) => 48.0, (_, false) => 104.0, _ => 88.0 } };
    for t in p.pictures.iter().rev() { let h = tall(t.id, false); v.push(Row { track: t.id, sound: false, y, h }); y += h + GAP; }
    y += SPLIT;
    for t in &p.sounds { let h = tall(t.id, true); v.push(Row { track: t.id, sound: true, y, h }); y += h + GAP; }
    (v, y + 24.0)
}
/// Where the volume line runs: -40 dB at the bottom, 12 at the top.
fn gain_y(r: Rect, db: f32) -> f32 { r.bottom() - 3.0 - ((db + 40.0) / 52.0).clamp(0.0, 1.0) * (r.height() - 20.0) }
fn body(r: Rect) -> Rect { if r.height() < 40.0 { r } else { Rect::from_min_max(pos2(r.left(), r.top() + 15.0), r.max) } }

pub fn show(ui: &mut Ui, ed: &mut Editor, area: Rect) {
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(area, egui::CornerRadius { sw: 12, se: 12, nw: 0, ne: 0 }, PANEL);
    ui.painter().hline(area.x_range(), area.top(), Stroke::new(1.0, LINE));
    tools(ui, ed, Rect::from_min_size(area.min, vec2(area.width(), TOOLS)));
    let top = area.top() + TOOLS;
    let ruler = Rect::from_min_max(pos2(area.left() + HEADS, top), pos2(area.right(), top + RULER));
    let lanes = Rect::from_min_max(pos2(area.left() + HEADS, ruler.bottom()), area.max - vec2(0.0, 2.0));
    let p = ed.p().clone();
    let (rw, high) = rows(&p, &ed.set);
    let l = &mut ed.line;
    (l.lanes, l.rows, l.high) = (lanes, rw, high);
    if l.fit { let end = p.end().max(SEC * 8) as f64 / SEC as f64; l.goal = ((lanes.width() - 60.0) as f64 / end).clamp(0.2, 600.0); l.scale = l.goal; l.left = 0.0; l.fit = false; }
    ui.painter().rect_filled(Rect::from_min_max(pos2(area.left(), top), pos2(area.right(), lanes.bottom())), egui::CornerRadius { sw: 12, se: 12, nw: 0, ne: 0 }, Color32::from_rgb(22, 24, 25));

    let resp = ui.interact(Rect::from_min_max(ruler.min, lanes.max), Eid::unique("lanes"), Sense::click_and_drag());
    navigate(ui, ed, &resp, lanes);
    pull(ui, ed, &resp, ruler);
    carried(ui, ed);

    let p = ed.p().clone();
    let (rw, high) = rows(&p, &ed.set);
    (ed.line.rows, ed.line.high) = (rw, high);
    // ---- the lanes ----
    let c = ui.painter().with_clip_rect(lanes.intersect(area));
    for i in 0..ed.line.rows.len() {
        let r = ed.line.row_rect(i);
        if r.bottom() < lanes.top() || r.top() > lanes.bottom() { continue; }
        let on = ed.spot == Spot::Track(ed.line.rows[i].track);
        c.rect_filled(r, 0.0, if on { Color32::from_rgb(38, 41, 44) } else { Color32::from_rgb(28, 30, 32) });
    }
    if p.end() == 0 && ed.busy == 0 { let g = c.layout(tr("Drag a video here to begin. You can also drop files straight from your folders.").into(), font(13.0), FAINT, lanes.width() - 60.0); c.galley(lanes.center() - g.size() * 0.5, g, FAINT); }
    let dt = ctx.input(|i| i.stable_dt).min(0.05);
    let glide = 1.0 - (-dt * 20.0).exp();
    let dragging = ed.line.drag.is_some();
    let hot = resp.hover_pos().filter(|_| !dragging).map(|q| hit(ed, &p, q));
    let mut moving = false;
    let mut chosen = vec![];
    for i in 0..ed.line.rows.len() {
        let row = ed.line.rows[i];
        let t = p.track(row.track).unwrap().clone();
        for k in &t.clips {
            let is = (k.at as f64, k.long as f64, row.y);
            let now = ed.line.glide.entry(k.id).or_insert(is);
            // Clips slide to their place when others are cut or moved; under the hand they follow at once.
            if dragging && ed.sel.contains(&k.id) || motion::calm() { *now = is; }
            else { let far = (is.0 - now.0).abs() + (is.1 - now.1).abs(); if far > 2.0 || (is.2 - now.2).abs() > 0.2 { let g = glide as f64; now.0 += (is.0 - now.0) * g; now.1 += (is.1 - now.1) * g; now.2 += (is.2 - now.2) * glide; moving = true; } else { *now = is; } }
            let (at, long, y) = *now;
            let r = Rect::from_min_max(pos2(ed.line.xf(at), lanes.top() + y - ed.line.scroll), pos2(ed.line.xf(at + long), lanes.top() + y - ed.line.scroll + row.h));
            if r.right() < lanes.left() - 2.0 || r.left() > lanes.right() + 2.0 || r.bottom() < lanes.top() || r.top() > lanes.bottom() { continue; }
            let r = Rect::from_min_max(pos2(r.left(), r.top()), pos2((r.right() - 1.0).max(r.left() + 1.5), r.bottom()));
            if ed.sel.contains(&k.id) { chosen.push((k.clone(), r, t.clone())); }
            clip(ui, &c, ed, &p, &t, k, r, hot);
        }
        cuts(&c, ed, &p, &t, row, hot);
    }
    if ed.line.glide.len() > 4000 { let ids: std::collections::HashSet<Id> = p.clips().map(|c| c.id).collect(); ed.line.glide.retain(|k, _| ids.contains(k)); }
    if moving { ctx.request_repaint(); }
    for (k, r, _) in &chosen { edge(&c, *r, ed, k, hot); }
    drops(&c, ed, &p, lanes);
    if let Some(Drag::Box { from, .. }) = &ed.line.drag && let Some(q) = ctx.input(|i| i.pointer.latest_pos()) { let r = Rect::from_two_pos(pos2(ed.line.x(from.0), from.1 + lanes.top() - ed.line.scroll), q); c.rect_filled(r, 3.0, ON.gamma_multiply(0.08)); c.rect_stroke(r, 3.0, Stroke::new(1.0, ON.gamma_multiply(0.7)), StrokeKind::Inside); }
    // Soft edges where tracks go on above or below.
    scale(ui, ed, &p, ruler, lanes, hot);
    heads(ui, ed, &p, Rect::from_min_max(pos2(area.left(), top), pos2(lanes.left(), lanes.bottom())), ruler);
    cursor(&ctx, ed, &resp, hot, ruler);
    bars(ui, ed, &p, lanes);
}
fn cursor(ctx: &egui::Context, ed: &Editor, resp: &egui::Response, hot: Option<Hit>, ruler: Rect) {
    use egui::CursorIcon as C;
    let c = match &ed.line.drag {
        Some(Drag::Edge { .. } | Drag::Cut { .. }) => C::ResizeColumn, Some(Drag::Fade { .. } | Drag::Slip { .. }) => C::ResizeHorizontal, Some(Drag::Gain { .. }) => C::ResizeVertical, Some(Drag::Move { .. } | Drag::Pan { .. }) => C::Grabbing, Some(_) => C::Default,
        None => { let Some(q) = resp.hover_pos() else { return }; if ruler.contains(q) && !matches!(hot, Some(Hit::Mark(_))) { return; } match hot { Some(Hit::Left(_) | Hit::Right(_) | Hit::CutEdge(..)) => C::ResizeColumn, Some(Hit::FadeIn(_) | Hit::FadeOut(_)) => C::ResizeHorizontal, Some(Hit::Gain(_)) => C::ResizeVertical, Some(Hit::Key(..) | Hit::Cut(_) | Hit::Mark(_)) => C::PointingHand, _ => return } }
    };
    ctx.set_cursor_icon(c);
}

// ---- looking around ----

fn navigate(ui: &Ui, ed: &mut Editor, resp: &egui::Response, lanes: Rect) {
    let ctx = ui.ctx();
    let end = ed.p().end();
    let (wheel, m, q, zoom) = ctx.input(|i| (i.smooth_scroll_delta(), i.modifiers, i.pointer.latest_pos(), i.zoom_delta()));
    let l = &mut ed.line;
    let over = resp.contains_pointer();
    let deep = (l.high - lanes.height()).max(0.0);
    if over && (zoom != 1.0 || m.ctrl && wheel.y != 0.0) {
        let k = if zoom != 1.0 { zoom as f64 } else { (wheel.y as f64 * 0.005).exp() };
        l.goal = (l.goal * k).clamp(0.2, 6000.0);
        if let Some(q) = q { let x = q.x - lanes.left(); l.anchor = Some((l.left + x as f64 / l.scale * SEC as f64, x)); }
    } else if over && wheel != Vec2::ZERO {
        let side = if m.shift || m.alt || deep <= 0.0 { wheel.x + wheel.y } else { l.scroll -= wheel.y; wheel.x };
        l.left -= side as f64 / l.scale * SEC as f64;
        l.anchor = None;
    }
    // Zooming runs softly, around the pointer or the playhead.
    if (l.goal / l.scale - 1.0).abs() > 0.002 {
        let x = l.x(ed.t) - lanes.left();
        let (t, x) = l.anchor.unwrap_or_else(|| if (0.0..lanes.width()).contains(&x) { (ed.t as f64, x) } else { (l.left + lanes.width() as f64 * 0.5 / l.scale * SEC as f64, lanes.width() * 0.5) });
        l.anchor = Some((t, x));
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let k = if motion::calm() { 1.0 } else { 1.0 - (-dt as f64 * 22.0).exp() };
        l.scale = (l.scale.ln() + (l.goal.ln() - l.scale.ln()) * k).exp();
        if (l.goal / l.scale - 1.0).abs() < 0.004 { l.scale = l.goal; }
        l.left = t - x as f64 / l.scale * SEC as f64;
        ctx.request_repaint();
    } else { l.scale = l.goal; l.anchor = None; }
    // The playhead stays in view while it runs.
    if ed.player.playing() && l.drag.is_none() {
        let x = l.x(ed.t) - lanes.left();
        let w = lanes.width();
        if x > w * 0.86 || x < 0.0 { let goal = ed.t as f64 - w as f64 * 0.14 / l.scale * SEC as f64; let far = goal - l.left; if x < 0.0 || x > w + 40.0 { l.left = goal; } else { l.left += far * 0.16; } }
    } else if ed.jumped && l.drag.is_none() {
        let x = l.x(ed.t) - lanes.left();
        if x < 4.0 || x > lanes.width() - 24.0 { l.left = ed.t as f64 - lanes.width() as f64 * if x < 4.0 { 0.2 } else { 0.6 } / l.scale * SEC as f64; }
    }
    let most = (end as f64 - lanes.width() as f64 * 0.3 / l.scale * SEC as f64).max(0.0);
    l.left = l.left.clamp(0.0, most.max(0.0));
    l.scroll = l.scroll.clamp(0.0, deep);
}
/// The thin bars that show which part is in view, and can be pulled.
fn bars(ui: &mut Ui, ed: &mut Editor, p: &Project, lanes: Rect) {
    let l = &mut ed.line;
    let view = lanes.width() as f64 / l.scale * SEC as f64;
    let all = (p.end() as f64 + view * 0.7).max(l.left + view);
    if view < all * 0.98 && p.end() > 0 {
        let r = Rect::from_min_max(pos2(lanes.left(), lanes.bottom() - 11.0), lanes.max - vec2(12.0, 0.0));
        let resp = ui.interact(r, Eid::unique("bar-x"), Sense::drag());
        let h = motion::ease(ui.ctx(), resp.id, resp.hovered() || resp.dragged(), 0.15);
        let b = Rect::from_min_size(pos2(r.left() + (l.left / all) as f32 * r.width(), r.bottom() - 7.0 - 2.0 * h), vec2(((view / all) as f32 * r.width()).max(24.0), 4.0 + 3.0 * h));
        ui.painter().rect_filled(b, 4.0, ON.gamma_multiply(0.16 + 0.24 * h));
        if resp.dragged() { l.left = (l.left + resp.drag_delta().x as f64 / r.width() as f64 * all).max(0.0); }
    }
    if l.high > lanes.height() {
        let r = Rect::from_min_max(pos2(lanes.right() - 11.0, lanes.top()), lanes.max);
        let resp = ui.interact(r, Eid::unique("bar-y"), Sense::drag());
        let h = motion::ease(ui.ctx(), resp.id, resp.hovered() || resp.dragged(), 0.15);
        let b = Rect::from_min_size(pos2(r.right() - 7.0 - 2.0 * h, r.top() + l.scroll / l.high * r.height()), vec2(4.0 + 3.0 * h, (lanes.height() / l.high * r.height()).max(24.0)));
        ui.painter().rect_filled(b, 4.0, ON.gamma_multiply(0.16 + 0.24 * h));
        if resp.dragged() { l.scroll += resp.drag_delta().y / r.height() * l.high; }
    }
}

// ---- what lies under the pointer ----

fn hit(ed: &Editor, p: &Project, q: Pos2) -> Hit {
    let l = &ed.line;
    if q.y < l.lanes.top() { return p.marks.iter().enumerate().filter(|(_, m)| (l.x(m.t) - q.x).abs() < 6.0).min_by(|a, b| (l.x(a.1.t) - q.x).abs().total_cmp(&(l.x(b.1.t) - q.x).abs())).map_or(Hit::None, |m| Hit::Mark(m.0)); }
    let Some(i) = l.row_at(q.y) else { return Hit::None };
    let row = l.rows[i];
    let r = l.row_rect(i);
    let Some(t) = p.track(row.track) else { return Hit::None };
    let rect = |c: &Clip| Rect::from_min_max(pos2(l.x(c.at), r.top()), pos2(l.x(c.end()), r.bottom()));
    // Transitions lie over the clips.
    for c in &t.clips { if let Some(x) = &c.cut { let (a, b) = (l.x(c.at - x.long / 2), l.x(c.at + x.long / 2)); let (a, b) = (a.min(l.x(c.at) - 9.0), b.max(l.x(c.at) + 9.0)); if q.x > a - 3.0 && q.x < b + 3.0 && q.y > r.center().y - 13.0 && q.y < r.center().y + 13.0 { if b - a > 34.0 { if q.x < a + 5.0 { return Hit::CutEdge(c.id, false); } if q.x > b - 5.0 { return Hit::CutEdge(c.id, true); } } return Hit::Cut(c.id); } } }
    // Keys of what is chosen.
    for c in t.clips.iter().filter(|c| ed.sel.contains(&c.id)) { let k = rect(c); if k.contains(q) && q.y > k.bottom() - 15.0 { if let Some(x) = c.key_times().into_iter().filter(|x| (l.x(c.at + x) - q.x).abs() < 6.0).min_by_key(|x| ((l.x(c.at + x) - q.x).abs() * 10.0) as i64) { return Hit::Key(c.id, x); } } }
    let near = 7.0f32;
    let mut best = (near, Hit::Row(t.id));
    for c in &t.clips {
        let k = rect(c);
        if q.x < k.left() - 4.0 || q.x > k.right() + 4.0 { continue; }
        let inside = q.x >= k.left() && q.x < k.right();
        let grip = near.min(k.width() * 0.3).max(2.0);
        if inside && k.width() > 34.0 && row.h > 40.0 && q.y < k.top() + 15.0 {
            let (a, b) = fades(c);
            if (l.x(c.at + a) - q.x).abs() < 7.0 && (a > 0 || q.x < k.left() + 13.0 && q.x > k.left() + 6.0) { return Hit::FadeIn(c.id); }
            if (l.x(c.end() - b) - q.x).abs() < 7.0 && (b > 0 || q.x > k.right() - 13.0 && q.x < k.right() - 6.0) { return Hit::FadeOut(c.id); }
        }
        let (dl, dr) = ((q.x - k.left()).abs(), (q.x - k.right()).abs());
        if dl <= if inside { grip } else { 4.0 } && dl < best.0 { best = (dl, Hit::Left(c.id)); }
        if dr <= if inside { grip } else { 4.0 } && dr < best.0 { best = (dr, Hit::Right(c.id)); }
        if inside && matches!(best.1, Hit::Row(_)) {
            if c.is_sound() && row.h > 40.0 && (gain_y(body(k), c.tone.gain.at((l.t(q.x) - c.at).clamp(0, c.long))) - q.y).abs() < 4.0 { best.1 = Hit::Gain(c.id); } else { best.1 = Hit::Body(c.id); }
        }
    }
    best.1
}
fn fades(c: &Clip) -> (T, T) { if c.is_sound() { (c.tone.rise, c.tone.fall) } else { (c.enter.map_or(0, |e| e.1), c.leave.map_or(0, |e| e.1)) } }
fn snaps(ed: &Editor, p: &Project, but: &[Id], head: bool) -> Vec<T> {
    let mut v: Vec<T> = vec![0];
    if head { v.push(ed.t); }
    v.extend(p.clips().filter(|c| !but.contains(&c.id)).flat_map(|c| [c.at, c.end()]));
    v.extend(p.marks.iter().map(|m| m.t));
    v
}
/// The smallest step that brings one of these times to a place worth stopping at.
fn snap(l: &Line, on: bool, to: &[T], times: &[T]) -> (T, Option<T>) { if !on { return (0, None); } let most = l.px(9.0); times.iter().flat_map(|t| to.iter().map(move |s| (s - t, *s))).filter(|d| d.0.abs() <= most).min_by_key(|d| d.0.abs()).map_or((0, None), |d| (d.0, Some(d.1))) }

// ---- pulling ----

fn pull(ui: &mut Ui, ed: &mut Editor, resp: &egui::Response, ruler: Rect) {
    let ctx = ui.ctx().clone();
    let (q, press, m, down, esc) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.press_origin(), i.modifiers, i.pointer.any_down(), i.key_pressed(Key::Escape)));
    let p = ed.p().clone();
    // Choosing happens on the press, not on the release: it feels quicker.
    if resp.contains_pointer() && ctx.input(|i| i.pointer.primary_pressed()) && let Some(q) = q {
        if ruler.contains(q) { match hit(ed, &p, q) { Hit::Mark(i) => { ed.sel.clear(); ed.spot = Spot::Mark(i); ed.go(p.marks[i].t); } _ => { let t = ed.line.t(q.x); let (d, s) = if m.ctrl { (0, None) } else { snap(&ed.line, ed.set.snap, &snaps(ed, &p, &[], false), &[t]) }; ed.line.snap = s; ed.scrub(t + d); ed.line.drag = Some(Drag::Head); } } }
        else {
            match hit(ed, &p, q) {
                Hit::Body(id) | Hit::Left(id) | Hit::Right(id) | Hit::FadeIn(id) | Hit::FadeOut(id) | Hit::Gain(id) => if m.alt && !m.ctrl { if !ed.sel.contains(&id) { ed.choose(id, false); ed.sel = vec![id]; } } else if m.shift || m.ctrl && !matches!(hit(ed, &p, q), Hit::Left(_) | Hit::Right(_)) { ed.choose(id, true) } else if !ed.sel.contains(&id) { ed.choose(id, false) } else if ed.sel.first() != Some(&id) { ed.sel.retain(|x| *x != id); ed.sel.insert(0, id); ed.spot = Spot::None; } else { ed.spot = Spot::None; },
                Hit::Key(id, t) => { if m.shift || m.ctrl { if ed.keys.contains(&(id, t)) { ed.keys.retain(|k| *k != (id, t)) } else { ed.keys.push((id, t)) } } else if !ed.keys.contains(&(id, t)) { ed.keys = vec![(id, t)]; } let at = p.clip(id).map_or(0, |c| c.at) + t; ed.go(at); }
                Hit::Cut(id) | Hit::CutEdge(id, _) => { ed.sel.clear(); ed.keys.clear(); ed.spot = Spot::Cut(id); }
                Hit::Row(_) | Hit::None => { if !m.shift && !m.ctrl { ed.sel.clear(); ed.keys.clear(); ed.spot = Spot::None; } }
                Hit::Mark(_) => {}
            }
        }
        ctx.request_repaint();
    }
    // A press that didn't move: only this one, and the playhead on an empty place.
    if resp.clicked() && let Some(q) = q && !ruler.contains(q) && !m.any() { match hit(ed, &p, q) { Hit::Body(id) if ed.sel.len() > p.tied(&[id]).len() => ed.choose(id, false), Hit::Row(_) | Hit::None => { let t = ed.line.t(q.x); ed.go(t); } _ => {} } }
    if resp.double_clicked() && let Some(q) = q && let Hit::Body(id) = hit(ed, &p, q) { if p.clip(id).is_some_and(|c| matches!(c.what, What::Text(_))) { ed.focus_text = true; } }
    if resp.drag_started_by(egui::PointerButton::Middle) && let Some(q) = press { ed.line.drag = Some(Drag::Pan { left: ed.line.left, scroll: ed.line.scroll, from: q }); }
    if resp.drag_started_by(egui::PointerButton::Primary) && let Some(q) = press && !matches!(ed.line.drag, Some(Drag::Head)) { begin(ed, &p, q, ruler, m); }
    menu(ui, ed, resp, &p);
    let Some(q) = q else { return };
    if esc && let Some(d) = ed.line.drag.take() { if let Drag::Move { base, .. } | Drag::Edge { base, .. } | Drag::Slip { base, .. } | Drag::Fade { base, .. } | Drag::Gain { base, .. } | Drag::Keys { base, .. } | Drag::Cut { base, .. } | Drag::Mark { base, .. } = d { ed.preview((*base).clone()); } ed.line.snap = None; return; }
    let Some(d) = ed.line.drag.take() else { return };
    // At the edge of the view it runs on.
    let l = ed.line.lanes;
    if !matches!(d, Drag::Pan { .. }) { let k = if q.x > l.right() - 26.0 { q.x - l.right() + 26.0 } else if q.x < l.left() + 14.0 { q.x - l.left() - 14.0 } else { 0.0 }; if k != 0.0 && ed.line.left + k as f64 > 0.0 { ed.line.left = (ed.line.left + (k.clamp(-60.0, 60.0) * 0.35) as f64 / ed.line.scale * SEC as f64).max(0.0); ctx.request_repaint(); } let k = if q.y > l.bottom() - 14.0 { 4.0 } else if q.y < l.top() + 10.0 && !matches!(d, Drag::Head) { -4.0 } else { 0.0 }; if k != 0.0 && ed.line.high > l.height() { ed.line.scroll = (ed.line.scroll + k).clamp(0.0, ed.line.high - l.height()); ctx.request_repaint(); } }
    let t = ed.line.t(q.x);
    let on = ed.set.snap != m.ctrl;
    ed.line.snap = None;
    let mut name = "";
    match &d {
        Drag::Head => { let (x, s) = snap(&ed.line, on, &snaps(ed, &p, &[], false), &[t]); ed.line.snap = s; ed.scrub(t + x); }
        Drag::Pan { left, scroll, from } => { ed.line.left = (left - (q.x - from.x) as f64 / ed.line.scale * SEC as f64).max(0.0); ed.line.scroll = scroll - (q.y - from.y); }
        Drag::Move { base, ids, lead, grab, row, copy } => {
            name = if *copy { tr("Duplicate") } else { tr("Move") };
            let c = base.clip(*lead).unwrap();
            let mut by = t - grab - c.at;
            let group: Vec<&Arc<Clip>> = base.clips().filter(|c| ids.contains(&c.id)).collect();
            let (a, z) = (group.iter().map(|c| c.at).min().unwrap_or(0), group.iter().map(|c| c.end()).max().unwrap_or(0));
            by = by.max(-a);
            let on = ed.set.snap;
            let (x, s) = snap(&ed.line, on, &snaps(ed, base, if *copy { &[] } else { ids }, true), &[a + by, z + by, c.at + by, c.end() + by]);
            by = if s.is_some() { by + x } else { base.fps.snap(a + by) - a };
            ed.line.snap = s;
            // How many tracks up or down, among those of its kind.
            let sound = c.is_sound();
            let n = ed.line.row_at(q.y).filter(|i| ed.line.rows[*i].sound == sound).map(|i| i as i32).unwrap_or_else(|| { let first = ed.line.row_rect(0); if !sound && q.y < first.top() { -1 } else if sound && q.y > ed.line.row_rect(ed.line.rows.len() - 1).bottom() { ed.line.rows.len() as i32 } else { *row as i32 } });
            let d = n - *row as i32;
            let tracks = if sound { [0, d] } else { [-d, 0] };
            let mut new = (**base).clone();
            if *copy {
                let v: Vec<(Id, Clip)> = base.tracks().flat_map(|t| t.clips.iter().filter(|c| ids.contains(&c.id)).map(|c| (t.id, (**c).clone()))).collect();
                let made = new.paste(&v, a + by);
                let _ = tracks;
                ed.sel = made;
            } else { new.shove(ids, by, tracks, m.ctrl); }
            ed.preview(new);
        }
        Drag::Edge { base, ids, lead, left, how } => {
            name = match how { How::Trim => tr("Trim"), How::Ripple => tr("Trim and close up"), How::Roll(_) => tr("Move the cut") };
            let c = base.clip(*lead).unwrap();
            let e = if *left { c.at } else { c.end() };
            let on = ed.set.snap;
            let (x, s) = snap(&ed.line, on, &snaps(ed, base, ids, true), &[t]);
            ed.line.snap = s;
            let by = if s.is_some() { t + x } else { base.fps.snap(t) } - e;
            let mut new = (**base).clone();
            match how { How::Roll(o) => { let (a, b) = if *left { (*o, *lead) } else { (*lead, *o) }; new.roll(a, b, by); } _ => { new.trim(ids, *left, by, *how == How::Ripple); } }
            // The picture at the edge is what matters now.
            if let Some(c) = new.clip(*lead) { let f = base.fps; let at = if *left { c.at } else { c.end() - f.one() }; if *how != How::Ripple || *left { ed.t = f.snap(at.max(0)); ed.jumped = true; } else { ed.t = f.snap(at.max(0)); } }
            ed.preview(new);
        }
        Drag::Slip { base, ids, from } => { name = tr("Slip"); let mut new = (**base).clone(); let v = base.clip(ids[0]).map_or(1.0, |c| c.speed.at(0) as f64); new.slip(ids, ((from - t) as f64 * v) as T); ed.preview(new); }
        Drag::Fade { base, id, out } => {
            name = tr("Fade");
            let mut new = (**base).clone();
            if let Some(c) = new.clip_mut(*id) {
                let (a, b) = fades(c);
                let v = if *out { (c.end() - t).clamp(0, c.long - a) } else { (t - c.at).clamp(0, c.long - b) };
                let v = if v < SEC / 60 { 0 } else { v };
                if c.is_sound() { if *out { c.tone.fall = v } else { c.tone.rise = v } }
                else { let s = if *out { &mut c.leave } else { &mut c.enter }; *s = (v > 0).then(|| (s.map_or(Move::Fade, |x| x.0), v)); }
            }
            ed.preview(new);
        }
        Drag::Gain { base, id, y, was } => {
            name = tr("Volume");
            let mut new = (**base).clone();
            let h = base.track_of(*id).and_then(|t| ed.line.rows.iter().find(|r| r.track == t.id)).map_or(40.0, |r| body(Rect::from_min_size(Pos2::ZERO, vec2(1.0, r.h))).height() - 20.0);
            let v = (was - (q.y - y) / h * 52.0).clamp(-60.0, 12.0);
            let v = if v < -40.0 { -60.0 } else if v.abs() < 0.8 { 0.0 } else { (v * 2.0).round() / 2.0 };
            let at = ed.t;
            if let Some(c) = new.clip_mut(*id) { let l = (at - c.at).clamp(0, c.long); if c.tone.gain.moves() { let d = v - was; for k in &mut c.tone.gain.keys { k.v = (k.v + d).clamp(-60.0, 12.0); } let _ = l; } else { c.tone.gain.v = v; } }
            ed.preview(new);
        }
        Drag::Keys { base, keys, lead } => {
            name = tr("Move keys");
            let Some(c) = base.clip(lead.0) else { return };
            let from = c.at + lead.1;
            let (x, s) = snap(&ed.line, ed.set.snap, &snaps(ed, base, &[], true), &[t]);
            ed.line.snap = s;
            let by = if s.is_some() { t + x } else { base.fps.snap(t) } - from;
            let mut new = (**base).clone();
            let mut now = vec![];
            for (id, k) in keys { if let Some(c) = new.clip_mut(*id) { let to = (k + by).clamp(0, c.long); now.push((*id, to)); if to != *k { c.each_anim(|a| if let Some(i) = a.near(*k, 0) { let mut x = a.keys.remove(i); x.t = to; a.keys.retain(|o| o.t != to); let i = a.keys.partition_point(|o| o.t < to); a.keys.insert(i, x); }); } } }
            ed.keys = now;
            ed.preview(new);
        }
        Drag::Cut { base, id, right } => { name = tr("Length of the transition"); let mut new = (**base).clone(); let room = base.cut_room(*id); if let Some(c) = new.clip_mut(*id) { let at = c.at; if let Some(x) = &mut c.cut { x.long = (if *right { t - at } else { at - t } * 2).clamp(SEC / 15, room); } } ed.preview(new); }
        Drag::Box { from, before } => {
            let l = &ed.line;
            let (a, z) = (from.0.min(t), from.0.max(t));
            let y = q.y - l.lanes.top() + l.scroll;
            let (y0, y1) = (from.1.min(y), from.1.max(y));
            let tracks: Vec<Id> = l.rows.iter().filter(|r| r.y < y1 && r.y + r.h > y0).map(|r| r.track).collect();
            let mut v = before.clone();
            for tr in p.tracks().filter(|t| tracks.contains(&t.id) && !t.locked) { for c in &tr.clips { if c.at < z && c.end() > a && !v.contains(&c.id) { v.push(c.id); } } }
            ed.sel = p.tied(&v);
        }
        Drag::Mark { base, i } => { name = tr("Move the mark"); let (x, s) = snap(&ed.line, ed.set.snap, &snaps(ed, base, &[], true).into_iter().filter(|s| *s != base.marks[*i].t).collect::<Vec<_>>(), &[t]); ed.line.snap = s; let mut new = (**base).clone(); new.marks[*i].t = base.fps.snap((t + x).max(0)); ed.preview(new); }
    }
    if down { ed.line.drag = Some(d); ctx.request_repaint(); return; }
    ed.line.snap = None;
    if let Drag::Move { base, .. } | Drag::Edge { base, .. } | Drag::Slip { base, .. } | Drag::Fade { base, .. } | Drag::Gain { base, .. } | Drag::Keys { base, .. } | Drag::Cut { base, .. } | Drag::Mark { base, .. } = d { ed.settle(name, base); }
    if let Some(o) = &mut ed.open { Arc::make_mut(&mut o.p).marks.sort_by_key(|m| m.t); }
}
fn begin(ed: &mut Editor, p: &Arc<Project>, q: Pos2, ruler: Rect, m: egui::Modifiers) {
    let base = p.clone();
    let t = ed.line.t(q.x);
    let locked = |id: Id| p.track_of(id).is_some_and(|t| t.locked);
    let h = hit(ed, p, q);
    if ruler.contains(q) { ed.line.drag = Some(if let Hit::Mark(i) = h { Drag::Mark { base, i } } else { Drag::Head }); return; }
    if let Hit::Body(id) | Hit::Left(id) | Hit::Right(id) | Hit::FadeIn(id) | Hit::FadeOut(id) | Hit::Gain(id) = h && locked(id) { ed.say(tr("This track is locked"), false); return; }
    ed.line.drag = Some(match h {
        Hit::Body(id) => {
            if !ed.sel.contains(&id) { ed.choose(id, false); }
            if m.alt && m.shift { Drag::Slip { base, ids: ed.sel.clone(), from: t } }
            else { let c = p.clip(id).unwrap(); let row = ed.line.row_at(q.y).unwrap_or(0); Drag::Move { ids: ed.sel.clone(), lead: id, grab: t - c.at, row, copy: m.alt, base } }
        }
        Hit::Left(id) | Hit::Right(id) => {
            let left = matches!(h, Hit::Left(_));
            let c = p.clip(id).unwrap();
            // Those that begin or end together with it are trimmed with it.
            let ids: Vec<Id> = p.clips().filter(|x| x.id == id || ed.sel.contains(&x.id) && !m.alt && if left { x.at == c.at } else { x.end() == c.end() }).map(|x| x.id).collect();
            let other = if left { p.before(id).map(|c| c.id) } else { p.track_of(id).and_then(|t| t.clips.iter().find(|x| x.at == c.end())).map(|c| c.id) };
            let how = if m.ctrl { How::Ripple } else if m.alt && let Some(o) = other { How::Roll(o) } else { How::Trim };
            Drag::Edge { base, ids, lead: id, left, how }
        }
        Hit::FadeIn(id) => Drag::Fade { base, id, out: false }, Hit::FadeOut(id) => Drag::Fade { base, id, out: true },
        Hit::Gain(id) => { let c = p.clip(id).unwrap(); Drag::Gain { id, y: q.y, was: c.tone.gain.at((t - c.at).clamp(0, c.long)), base } }
        Hit::Key(id, k) => { if !ed.keys.contains(&(id, k)) { ed.keys = vec![(id, k)]; } Drag::Keys { base, keys: ed.keys.clone(), lead: (id, k) } }
        Hit::CutEdge(id, right) => Drag::Cut { base, id, right },
        Hit::Cut(_) => return,
        _ => Drag::Box { from: (t, q.y - ed.line.lanes.top() + ed.line.scroll), before: if m.shift || m.ctrl { ed.sel.clone() } else { vec![] } },
    });
}

fn menu(ui: &mut Ui, ed: &mut Editor, resp: &egui::Response, p: &Arc<Project>) {
    let id = Eid::unique("line-menu");
    if resp.secondary_clicked() && let Some(q) = resp.interact_pointer_pos() { let h = hit(ed, p, q); if let Hit::Body(c) | Hit::Left(c) | Hit::Right(c) | Hit::Gain(c) | Hit::FadeIn(c) | Hit::FadeOut(c) = h && !ed.sel.contains(&c) { ed.choose(c, false); } if let Hit::Key(c, t) = h && !ed.keys.contains(&(c, t)) { ed.keys = vec![(c, t)]; } let k = match h { Hit::Key(..) => 1u8, Hit::Body(_) | Hit::Left(_) | Hit::Right(_) | Hit::Gain(_) | Hit::FadeIn(_) | Hit::FadeOut(_) => 2, _ => 0 }; ui.data_mut(|d| { d.insert_temp(id, k); d.insert_temp(id.with("t"), ed.line.t(q.x)) }); }
    let kind: u8 = ui.data(|d| d.get_temp(id)).unwrap_or(0);
    egui::Popup::context_menu(resp).frame(card().inner_margin(6)).show(|ui| {
        ui.set_width(236.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        let mut go = |ui: &mut Ui, i: Icon, n: &'static str, k: &str| { let c = item(ui, Some(i), tr(n), k).clicked(); if c { ui.close(); } c };
        match kind {
            1 => { for e in Ease::ALL { let on = ed.keys.first().and_then(|k| p.clip(k.0).and_then(|c| c.props().into_iter().filter_map(|x| c.anim(x)).find_map(|a| a.near(k.1, 0).map(|i| a.keys[i].ease)))) == Some(e); if item_on(ui, Some(CURVE), tr(ease_name(e)), "", on).clicked() { ease_all(ed, e); ui.close(); } } rule(ui); if go(ui, TRASH, "Remove", "Del") { ed.delete(false); } }
            2 => {
                let first = ed.first();
                if go(ui, SCISSORS, "Cut at the playhead", "S") { ed.split(); }
                if go(ui, COPY, "Copy", "Ctrl+C") { ed.copy(); }
                if ed.fx_board.is_some() && go(ui, PALETTE, "Paste look", "Ctrl+Shift+V") { ed.paste_look(); }
                if go(ui, PLUS, "Duplicate", "Ctrl+D") { ed.double(); }
                rule(ui);
                if go(ui, if first.as_ref().is_some_and(|c| c.link != 0) { UNLINK } else { LINK }, if first.as_ref().is_some_and(|c| c.link != 0) { "Unlink" } else { "Link" }, "Ctrl+L") { ed.link(); }
                if go(ui, if first.as_ref().is_some_and(|c| c.on) { EYE_OFF } else { EYE }, if first.as_ref().is_some_and(|c| c.on) { "Hide" } else { "Show" }, "V") { let ids = ed.sel.clone(); let on = !first.as_ref().unwrap().on; ed.change(tr("Show or hide"), None, |p| for i in ids { if let Some(c) = p.clip_mut(i) { c.on = on } }); }
                if first.as_ref().is_some_and(|c| c.what.runs()) && go(ui, REWIND, "Play backwards", "") { let ids = ed.sel.clone(); ed.change(tr("Play backwards"), None, |p| for i in ids { if let Some(c) = p.clip_mut(i) && c.what.runs() { c.back = !c.back } }); }
                rule(ui);
                ui.horizontal(|ui| { ui.add_space(8.0); ui.spacing_mut().item_spacing.x = 5.0; for (n, c) in TAPES.iter().enumerate() { let (r, b) = ui.allocate_exact_size(Vec2::splat(21.0), Sense::click()); let h = motion::ease(ui.ctx(), b.id, b.hovered(), 0.1); ui.painter().rect_filled(r.shrink(2.0 - h), 5.0, *c); if b.clicked() { let ids = ed.sel.clone(); ed.change(tr("Colour"), None, |p| for i in ids { if let Some(c) = p.clip_mut(i) { c.color = n as u8 + 1 } }); ui.close(); } } });
                rule(ui);
                if go(ui, CLOSE_GAP, "Delete and close the gap", "Shift+Del") { ed.delete(true); }
                if go(ui, TRASH, "Delete", "Del") { ed.delete(false); }
            }
            _ => {
                if !ed.clip_board.is_empty() && go(ui, COPY, "Paste", "Ctrl+V") { ed.paste(); }
                if go(ui, MARK, "Set a mark", "M") { ed.mark(); }
                let t: T = ui.data(|d| d.get_temp(id.with("t"))).unwrap_or(0);
                let gap = |p: &Project| { let a = p.clips().map(|c| c.end()).filter(|e| *e <= t).max().unwrap_or(0); let b = p.clips().map(|c| c.at).filter(|a| *a > t).min(); b.filter(|b| *b > a && !p.clips().any(|c| c.at < *b && c.end() > a)).map(|b| (a, b)) };
                if let Some((a, b)) = gap(p) && go(ui, CLOSE_GAP, "Close this gap", "") { ed.change(tr("Close the gap"), None, |p| p.close(a, b)); }
                rule(ui);
                if go(ui, FILM, "New picture track", "") { ed.change(tr("New track"), None, |p| { let id = p.add_track(false, usize::MAX); let n = p.pictures.len(); if let Some(t) = p.track_mut(id) { t.name = format!("{} {n}", tr("Picture")); } }); }
                if go(ui, MUSIC, "New sound track", "") { ed.change(tr("New track"), None, |p| { let id = p.add_track(true, usize::MAX); let n = p.sounds.len(); if let Some(t) = p.track_mut(id) { t.name = format!("{} {n}", tr("Sound")); } }); }
            }
        }
    });
}
pub fn ease_name(e: Ease) -> &'static str { match e { Ease::Line => "Even", Ease::Soft => "Soft", Ease::In => "Slow start", Ease::Out => "Slow end", Ease::Over => "Past the goal", Ease::Bounce => "Bounce", Ease::Spring => "Spring", Ease::Hold => "Jump", Ease::Curve(_) => "Own curve" } }
pub fn ease_all(ed: &mut Editor, e: Ease) { let keys = ed.keys.clone(); ed.change(tr("Curve"), None, |p| for (id, t) in keys { if let Some(c) = p.clip_mut(id) { c.each_anim(|a| if let Some(i) = a.near(t, 0) { a.keys[i].ease = e }); } }); }

// ---- things from the shelf and from outside ----

fn carried(ui: &Ui, ed: &mut Editor) {
    ed.line.drop_on = None;
    let Some(c) = ed.carry.clone() else { return };
    let Some(q) = ui.input(|i| i.pointer.latest_pos()) else { return };
    let Some((t, on)) = ed.line.place(q) else { return };
    let p = ed.p().clone();
    match c.thing {
        Thing::Effect(_) | Thing::Mine(_) => { let sound = match c.thing { Thing::Effect(k) => fx::sound_effect(k).is_some(), Thing::Mine(k) => ed.mine.iter().any(|m| m.id == k && m.sound), _ => false }; let over = on.and_then(|o| p.track(o)).and_then(|k| k.at(t).map(|i| k.clips[i].clone())).filter(|c| c.is_sound() == sound); if let Some(o) = over { ed.line.drop_on = Some((t, on, Some(o.id))); } }
        Thing::Cut(_) => {
            let far = ed.line.px(90.0);
            let best = on.and_then(|o| p.track(o)).and_then(|k| k.clips.iter().filter(|c| !c.is_sound() && p.before(c.id).is_some() && (c.at - t).abs() < far).min_by_key(|c| (c.at - t).abs()).map(|c| c.id));
            if let Some(b) = best { ed.line.drop_on = Some((t, on, Some(b))); }
        }
        Thing::Media(m) if on.and_then(|o| p.track(o)).and_then(|k| k.at(t).map(|i| crate::plans::is_hole(&p, &k.clips[i]))).unwrap_or(false) && p.media(m).is_some_and(|m| m.kind != MediaKind::Sound) => { let id = on.and_then(|o| p.track(o)).and_then(|k| k.at(t).map(|i| k.clips[i].id)); ed.line.drop_on = Some((t, on, id)); }
        ref th => {
            let long = length(&p, th);
            let start = t - long.min(ed.line.px(40.0));
            let start = start.max(0);
            let (x, s) = snap(&ed.line, ed.set.snap, &snaps(ed, &p, &[], true), &[start, start + long]);
            ed.line.snap = s;
            let sound = matches!(th, Thing::Made(_)) || matches!(th, Thing::Media(m) if p.media(*m).is_some_and(|m| m.kind == MediaKind::Sound));
            let on = on.filter(|o| p.sounds.iter().any(|t| t.id == *o) == sound);
            ed.line.drop_on = Some((if s.is_some() { (start + x).max(0) } else { p.fps.snap(start) }, on, None));
        }
    }
}
fn length(p: &Project, th: &Thing) -> T { match th { Thing::Media(m) => p.media(*m).map_or(SEC, |m| if m.endless() { 4 * SEC } else { m.long }), Thing::Made(_) => SEC, Thing::Adjust => 4 * SEC, Thing::Keys(m) => p.media(*m).map_or(SEC, |m| m.long), _ => 3 * SEC } }
fn drops(c: &Painter, ed: &mut Editor, p: &Project, lanes: Rect) {
    let glow = |r: Rect, color: Color32| { c.rect_filled(r, 6.0, color.gamma_multiply(0.35)); c.rect_stroke(r, 6.0, Stroke::new(2.0, ON), StrokeKind::Inside); };
    if let Some((t, on)) = ed.line.drop { let x = ed.line.x(p.fps.snap(t)); let r = on.and_then(|o| ed.line.rows.iter().position(|r| r.track == o)).map_or(lanes, |i| ed.line.row_rect(i)); glow(Rect::from_min_size(pos2(x, r.top()), vec2(160.0, r.height().min(60.0))), FILMS); }
    let (Some((t, on, over)), Some(car)) = (ed.line.drop_on, ed.carry.clone()) else { return };
    if let Some(id) = over {
        let (Some(k), Some(tr)) = (p.clip(id), p.track_of(id)) else { return };
        let Some(i) = ed.line.rows.iter().position(|r| r.track == tr.id) else { return };
        let r = ed.line.row_rect(i);
        if matches!(car.thing, Thing::Cut(_)) { let x = ed.line.x(k.at); glow(Rect::from_center_size(pos2(x, r.center().y), vec2(44.0, r.height() + 4.0)), ON); } else { glow(Rect::from_min_max(pos2(ed.line.x(k.at), r.top()), pos2(ed.line.x(k.end()), r.bottom())), ADJUST); }
        return;
    }
    let long = length(p, &car.thing);
    let sound = matches!(car.thing, Thing::Made(_)) || matches!(car.thing, Thing::Media(m) if p.media(m).is_some_and(|m| m.kind == MediaKind::Sound));
    // The track it will end up on.
    let list = if sound { &p.sounds } else { &p.pictures };
    let from = on.and_then(|o| list.iter().position(|t| t.id == o)).unwrap_or(if sound || matches!(car.thing, Thing::Media(_)) { 0 } else { list.iter().rposition(|t| !t.clips.is_empty()).unwrap_or(0) });
    let to = (from..list.len()).find(|i| !list[*i].locked && list[*i].free(t, t + long, &[]));
    let r = match to { Some(i) => { let id = list[i].id; ed.line.rows.iter().position(|r| r.track == id).map(|i| ed.line.row_rect(i)) } None if sound => Some(ed.line.row_rect(ed.line.rows.len() - 1).translate(vec2(0.0, 52.0))), None => Some(Rect::from_min_size(lanes.min, vec2(lanes.width(), 8.0))) };
    let Some(r) = r else { return };
    let q = Rect::from_min_max(pos2(ed.line.x(t), r.top()), pos2(ed.line.x(t + long), r.bottom()));
    glow(q, car.color);
    if q.height() > 20.0 { c.with_clip_rect(q.shrink(5.0).intersect(lanes)).text(pos2(q.left().max(lanes.left()) + 8.0, q.center().y), Align2::LEFT_CENTER, &car.name, bold(12.0), TEXT); }
}

// ---- painting ----

#[allow(clippy::too_many_arguments)]
fn clip(ui: &Ui, c: &Painter, ed: &mut Editor, p: &Arc<Project>, on_track: &Track, k: &Arc<Clip>, r: Rect, hot: Option<Hit>) {
    let lanes = ed.line.lanes;
    let color = tape(k);
    let live = k.on && p.plays(on_track);
    let fade = if live { 1.0 } else { 0.38 };
    let seen = Rect::from_min_max(pos2(r.left().max(lanes.left() - 8.0), r.top()), pos2(r.right().min(lanes.right() + 8.0), r.bottom()));
    let q = c.with_clip_rect(seen.intersect(c.clip_rect()));
    let round = 6.0f32.min(r.width() * 0.4);
    let low = r.height() < 40.0;
    let b = body(r);
    let media = k.what.media().and_then(|m| p.media(m)).cloned();
    let pic = matches!(k.what, What::Film { .. } | What::Image { .. });
    q.rect_filled(r, round, if low || !(pic || k.is_sound()) { color.gamma_multiply(fade) } else { deep(color).lerp_to_gamma(Color32::from_rgb(28, 30, 32), 1.0 - fade) });
    if !low && r.width() > 4.0 {
        if pic && let Some(m) = &media {
            // Little pictures, tied to the film and not to the edge of the clip, so that they don't dance while it is trimmed.
            let shape = if m.w > 0 { m.w as f32 / m.h as f32 } else { 16.0 / 9.0 };
            let w = (b.height() * shape).max(12.0);
            let film = m.kind == MediaKind::Film;
            let per = ed.line.px(w);
            // Which picture of the film: in steps that double, so that zooming doesn't ask for new ones all the time.
            let speed = k.speed.at(0).max(0.05) as f64;
            let step = { let want = us(per) as f64 * speed; 2f64.powf((want / 250_000.0).log2().floor()).max(0.125) * 250_000.0 } as i64;
            let first = ((lanes.left() - r.left()) / w).floor().max(0.0) as i64;
            let last = (((lanes.right() - r.left()) / w).ceil().max(0.0) as i64).min((r.width() / w).ceil() as i64);
            for n in first..last {
                let x = r.left() + n as f32 * w;
                let at = if film { let t = ed.line.px(w * n as f32 + w * 0.4).min(k.long); (k.source_us(t).clamp(0, us(m.long)) / step) * step } else { 0 };
                let s = Place { media: m.id, at };
                if !ed.tiles.strip.has(s) && !ed.strips.fails.contains(&m.id) { ed.strips.ask(s, &m.path, m.kind, m.turn); }
                if let Some((id, uv)) = ed.tiles.strip.get(s) { let g = Rect::from_min_size(pos2(x, b.top()), vec2(w, b.height())); q.with_clip_rect(b.intersect(q.clip_rect())).image(id, g, uv, Color32::from_white_alpha((235.0 * fade) as u8)); }
            }
            // The corners below are round like the clip.
            for (cx, right) in [(r.left(), false), (r.right(), true)] { corner(&q, pos2(cx, r.bottom()), round, right); }
        } else if k.is_sound() && let Some(m) = &media && let What::Sound { stream, .. } = k.what {
            if let Some(l) = ed.strips.line(m.id, &m.path, stream) {
                let (a, z) = (k.source_us(0) as f32 / 1e4, k.source_us(k.long) as f32 / 1e4);
                let g = k.tone.gain.at((ed.t - k.at).clamp(0, k.long));
                let h = (b.height() - 6.0) * if g <= -59.5 { 0.02 } else { 10f32.powf(g / 20.0 * 0.6).min(1.25) };
                wave(&q, Rect::from_center_size(pos2(r.center().x, b.center().y), vec2(r.width(), h.min(b.height()))), &l, a, z, color.lerp_to_gamma(Color32::WHITE, 0.28).gamma_multiply(fade));
            }
        }
        // The tape across the top, with the name on it.
        if pic || k.is_sound() { q.rect_filled(Rect::from_min_max(r.min, pos2(r.right(), r.top() + 15.0)), egui::CornerRadius { nw: round as u8, ne: round as u8, sw: 0, se: 0 }, color.gamma_multiply(fade)); }
    }
    let gone = media.as_ref().is_some_and(|m| !m.path.is_empty() && ed.strips.fails.contains(&m.id) && !Path::new(&m.path).exists());
    if gone { let mut x = seen.left() - r.height(); while x < seen.right() { q.line_segment([pos2(x, r.bottom()), pos2(x + r.height(), r.top())], Stroke::new(1.5, REC.gamma_multiply(0.5))); x += 11.0; } }
    // Fades.
    let (fa, fb) = fades(k);
    if !low {
        let tri = |a: Pos2, b_: Pos2, d: Pos2| q.add(egui::Shape::convex_polygon(vec![a, b_, d], Color32::from_black_alpha(110), Stroke::NONE));
        if fa > 0 { let x = ed.line.x(k.at + fa).min(r.right()); tri(pos2(r.left(), b.top()), pos2(x, b.top()), pos2(r.left(), b.bottom())); q.line_segment([pos2(r.left(), b.bottom()), pos2(x, b.top())], Stroke::new(1.2, ON.gamma_multiply(0.8))); }
        if fb > 0 { let x = ed.line.x(k.end() - fb).max(r.left()); tri(pos2(r.right(), b.top()), pos2(x, b.top()), pos2(r.right(), b.bottom())); q.line_segment([pos2(r.right(), b.bottom()), pos2(x, b.top())], Stroke::new(1.2, ON.gamma_multiply(0.8))); }
    }
    let on = matches!(hot, Some(Hit::Body(i) | Hit::Left(i) | Hit::Right(i) | Hit::FadeIn(i) | Hit::FadeOut(i) | Hit::Gain(i)) if i == k.id);
    if k.is_sound() && !low {
        // The volume.
        let g = &k.tone.gain;
        let a = if on || g.moves() || g.v != 0.0 { 0.85 } else { 0.25 };
        if g.moves() { let n = ((seen.width() / 4.0) as usize).clamp(2, 400); let pts: Vec<Pos2> = (0..=n).map(|i| { let x = seen.left() + seen.width() * i as f32 / n as f32; pos2(x, gain_y(b, g.at((ed.line.t(x) - k.at).clamp(0, k.long)))) }).collect(); q.add(egui::Shape::line(pts, Stroke::new(1.4, ON.gamma_multiply(a)))); }
        else { q.hline(seen.x_range(), gain_y(b, g.v), Stroke::new(1.2, ON.gamma_multiply(a))); }
        if (on || matches!(ed.line.drag, Some(Drag::Gain { id, .. }) if id == k.id)) && r.width() > 60.0 { let v = g.at((ed.t - k.at).clamp(0, k.long)); if v != 0.0 || matches!(ed.line.drag, Some(Drag::Gain { .. })) { let s = if v <= -59.5 { tr("silent").to_string() } else { format!("{v:+.1} dB") }; let g2 = q.layout_no_wrap(s, bold(10.5), Color32::WHITE); let at = pos2(seen.left() + 6.0, (gain_y(b, v) - 15.0).max(b.top())); q.rect_filled(Rect::from_min_size(at, g2.size() + vec2(8.0, 2.0)), 4.0, Color32::from_black_alpha(170)); q.galley(at + vec2(4.0, 1.0), g2, Color32::WHITE); } }
    }
    // The name stays in view when the clip begins further left.
    if r.width() > 26.0 {
        // The handle of the fade stands in this corner.
        let held = (on || ed.sel.contains(&k.id)) && r.width() > 34.0 && r.height() > 40.0 && r.left() + 9.0 >= lanes.left() && fades(k).0 == 0;
        let x = seen.left().max(lanes.left()) + if held { 16.0 } else { 7.0 };
        let ink = ink(color);
        let ty = if low { r.center().y } else if pic || k.is_sound() { r.top() + 7.5 } else { r.top() + 14.0 };
        let mut right = seen.right() - 5.0;
        let mut badge = |s: String| { let g = q.layout_no_wrap(s, bold(10.0), ink); right -= g.size().x + 2.0; if right > x + 20.0 { q.galley(pos2(right, ty - g.size().y * 0.5), g, ink); } right -= 5.0; };
        if k.speed.moves() { badge("~×".into()); } else if k.speed.v != 1.0 { badge(format!("{}×", (k.speed.v * 100.0).round() / 100.0)); }
        if k.back { badge("◂".replace('◂', "<")); }
        if k.fx.iter().chain(&k.tone.fx).any(|f| f.on) && right > x + 40.0 { SPARKLES.paint(&q, pos2(right - 6.0, ty), 11.0, true, ink); right -= 16.0; }
        if k.link == 0 && media.as_ref().is_some_and(|m| m.kind == MediaKind::Film && !m.sounds.is_empty()) && right > x + 40.0 && k.is_sound() { UNLINK.paint(&q, pos2(right - 6.0, ty), 10.0, false, ink); right -= 14.0; }
        let name = label(k, p);
        let w = right - x;
        if w > 14.0 { let s = if ed.line.goal == ed.line.scale { shorten(ui, &name, w, 11.0) } else { name }; q.with_clip_rect(Rect::from_min_max(pos2(x, r.top()), pos2(right, r.bottom())).intersect(q.clip_rect())).text(pos2(x, ty), Align2::LEFT_CENTER, s, if low || !pic { bold(11.0) } else { bold(10.5) }, ink); }
        // What a text says, larger, where there is room for it.
        if let What::Text(t) = &k.what && r.height() > 80.0 { q.text(pos2(x, r.center().y + 8.0), Align2::LEFT_CENTER, t.s.lines().next().unwrap_or(""), bold(16.0), ink); }
    }
    if on && !ed.sel.contains(&k.id) { q.rect_stroke(r, round, Stroke::new(1.0, ON.gamma_multiply(0.5)), StrokeKind::Inside); }
}
/// Hides what sticks out of a round corner.
fn corner(p: &Painter, at: Pos2, r: f32, right: bool) {
    let s = if right { -1.0 } else { 1.0 };
    let mut v = vec![at];
    for i in 0..=5 { let a = i as f32 / 5.0 * std::f32::consts::FRAC_PI_2; v.push(at + vec2(s * r * (1.0 - a.sin()), -r * (1.0 - a.cos()))); }
    let bg = Color32::from_rgb(28, 30, 32);
    let mut m = egui::Mesh::default();
    for q in &v { m.colored_vertex(*q, bg); }
    for i in 1..v.len() as u32 - 1 { m.add_triangle(0, i, i + 1); }
    p.add(m);
}
/// The white edge of a chosen clip, its handles and its keys.
fn edge(c: &Painter, r: Rect, ed: &Editor, k: &Clip, hot: Option<Hit>) {
    let first = ed.sel.first() == Some(&k.id);
    c.rect_stroke(r, 6.0f32.min(r.width() * 0.4), Stroke::new(2.0, if first { ON } else { ON.gamma_multiply(0.75) }), StrokeKind::Inside);
    if r.width() > 30.0 { for (x, id) in [(r.left() + 4.5, Hit::Left(k.id)), (r.right() - 4.5, Hit::Right(k.id))] { let on = hot == Some(id); c.rect_filled(Rect::from_center_size(pos2(x, r.center().y), vec2(if on { 3.0 } else { 2.0 }, (r.height() * 0.4).min(20.0))), 2.0, ON.gamma_multiply(if on { 1.0 } else { 0.8 })); } }
    if r.width() > 34.0 && r.height() > 40.0 { let (a, b) = fades(k); for (x, on) in [(ed.line.x(k.at + a).max(r.left() + 9.0), hot == Some(Hit::FadeIn(k.id))), (ed.line.x(k.end() - b).min(r.right() - 9.0), hot == Some(Hit::FadeOut(k.id)))] { c.circle(pos2(x, r.top() + 8.0), if on { 5.0 } else { 3.6 }, ON, Stroke::new(1.0, Color32::from_black_alpha(140))); } }
    // One diamond for every time at which something has a key.
    for t in k.key_times() {
        let q = pos2(ed.line.x(k.at + t), r.bottom() - 7.0);
        if q.x < r.left() - 1.0 || q.x > r.right() + 1.0 { continue; }
        let on = ed.keys.contains(&(k.id, t));
        let s = if hot == Some(Hit::Key(k.id, t)) || on { 5.6 } else { 4.6 };
        c.add(egui::Shape::convex_polygon(vec![q + vec2(0.0, -s), q + vec2(s, 0.0), q + vec2(0.0, s), q + vec2(-s, 0.0)], if on { HEAD } else { ON }, Stroke::new(1.0, Color32::from_black_alpha(190))));
    }
}
fn cuts(c: &Painter, ed: &Editor, p: &Project, t: &Track, row: Row, hot: Option<Hit>) {
    let lanes = ed.line.lanes;
    let y = lanes.top() + row.y - ed.line.scroll + row.h * 0.5;
    for k in &t.clips {
        let Some(x) = &k.cut else { continue };
        if p.before(k.id).is_none() { continue; }
        let m = ed.line.x(k.at);
        let w = (x.long as f64 / SEC as f64 * ed.line.scale) as f32;
        let r = Rect::from_center_size(pos2(m, y), vec2(w.max(18.0), 22.0f32.min(row.h - 4.0)));
        if r.right() < lanes.left() || r.left() > lanes.right() { continue; }
        let on = ed.spot == Spot::Cut(k.id);
        let h = matches!(hot, Some(Hit::Cut(i) | Hit::CutEdge(i, _)) if i == k.id);
        c.rect_filled(r.expand(1.0), 7.0, Color32::from_black_alpha(150));
        c.rect_filled(r, 6.0, if on { ON } else if h { Color32::from_rgb(110, 116, 121) } else { Color32::from_rgb(78, 83, 88) });
        BLEND.paint(c, r.center(), 13.0, true, if on { ON_TEXT } else { TEXT });
    }
}

// ---- the ruler, the playhead and the marks ----

fn scale(ui: &Ui, ed: &Editor, p: &Project, ruler: Rect, lanes: Rect, hot: Option<Hit>) {
    let l = &ed.line;
    let c = ui.painter().with_clip_rect(Rect::from_min_max(ruler.min, pos2(ruler.right(), ruler.bottom())));
    c.rect_filled(ruler, 0.0, PANEL);
    c.hline(ruler.x_range(), ruler.bottom() - 0.5, Stroke::new(1.0, Color32::from_rgb(18, 19, 20)));
    let one = p.fps.one() as f64 / SEC as f64;
    let steps = [one, one * 2.0, one * 5.0, one * 10.0, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0, 3600.0, 7200.0];
    let step = steps.iter().copied().find(|s| s * l.scale >= 78.0).unwrap_or(14400.0);
    let parts = if step <= one * 1.01 { 1 } else if step <= one * 10.5 { (step / one).round() as i64 } else if step == 15.0 || step == 30.0 { 3 } else if step == 60.0 || step == 120.0 { 4 } else { 5 };
    let from = (l.left / SEC as f64 / step).floor() as i64;
    let to = ((l.left / SEC as f64 + ruler.width() as f64 / l.scale) / step).ceil() as i64;
    // Where a mark has a name, that name stands instead of the time.
    let named: Vec<(f32, f32)> = p.marks.iter().filter(|m| !m.name.is_empty()).map(|m| { let x = l.x(m.t); (x - 8.0, x + 14.0 + c.layout_no_wrap(m.name.clone(), bold(10.5), DIM).size().x) }).collect();
    for i in from..=to {
        let s = i as f64 * step;
        let x = l.x(from_secs(s));
        for k in 0..parts { let x = l.x(from_secs(s + step * k as f64 / parts as f64)); c.vline(x, egui::Rangef::new(ruler.bottom() - if k == 0 { 9.0 } else { 4.0 }, ruler.bottom()), Stroke::new(1.0, FAINT.gamma_multiply(if k == 0 { 0.9 } else { 0.5 }))); }
        let text = if step < 1.0 { clock(from_secs(s), p.fps) } else { short(from_secs(s) + 100) };
        let g = c.layout_no_wrap(text, font(10.5), DIM);
        if named.iter().any(|n| x + 7.0 < n.1 && x + 7.0 + g.size().x > n.0) { continue; }
        c.galley(pos2(x + 7.0, ruler.top() + 9.0 - g.size().y * 0.5), g, DIM);
    }
    let all = ui.painter().with_clip_rect(Rect::from_min_max(ruler.min, lanes.max));
    for (i, m) in p.marks.iter().enumerate() {
        let x = l.x(m.t);
        if x < ruler.left() - 8.0 || x > ruler.right() + 8.0 { continue; }
        let on = ed.spot == Spot::Mark(i);
        let col = if on { ON } else if m.color == 0 { WORDS } else { TAPES[(m.color as usize) % 8] };
        all.vline(x, egui::Rangef::new(ruler.bottom(), lanes.bottom()), Stroke::new(1.0, col.gamma_multiply(if on { 0.7 } else { 0.28 })));
        let s = if on || hot == Some(Hit::Mark(i)) { 1.2 } else { 1.0 };
        let y = ruler.bottom() - 3.0;
        all.add(egui::Shape::convex_polygon(vec![pos2(x - 4.5 * s, y - 13.0 * s), pos2(x + 4.5 * s, y - 13.0 * s), pos2(x + 4.5 * s, y - 4.0), pos2(x, y), pos2(x - 4.5 * s, y - 4.0)], col, Stroke::NONE));
        if !m.name.is_empty() { let g = all.layout_no_wrap(m.name.clone(), bold(10.5), col); all.rect_filled(Rect::from_min_size(pos2(x + 5.0, y - 15.0), g.size() + vec2(8.0, 2.0)), 3.0, PANEL); all.galley(pos2(x + 8.0, y - 14.5), g, col); }
    }
    if let Some(s) = l.snap { let x = l.x(s); all.vline(x, egui::Rangef::new(ruler.bottom(), lanes.bottom()), Stroke::new(1.0, ON.gamma_multiply(0.85))); }
    // The playhead.
    let x = l.x(ed.t);
    if x >= ruler.left() - 8.0 && x <= ruler.right() + 8.0 {
        all.vline(x, egui::Rangef::new(ruler.top() + 10.0, lanes.bottom()), Stroke::new(1.6, HEAD));
        let y = ruler.top() + 5.0;
        all.add(egui::Shape::convex_polygon(vec![pos2(x - 6.0, y), pos2(x + 6.0, y), pos2(x + 6.0, y + 8.0), pos2(x, y + 15.0), pos2(x - 6.0, y + 8.0)], HEAD, Stroke::NONE));
    }
    // Everything that has no picture yet lies in the shade.
    let end = l.x(p.end());
    if p.end() > 0 && end < lanes.right() { all.rect_filled(Rect::from_min_max(pos2(end.max(lanes.left()), lanes.top()), lanes.max), 0.0, Color32::from_black_alpha(46)); }
}

// ---- the heads of the tracks ----

fn heads(ui: &mut Ui, ed: &mut Editor, p: &Arc<Project>, area: Rect, ruler: Rect) {
    ui.painter().rect_filled(area, egui::CornerRadius { sw: 12, ..Default::default() }, PANEL);
    ui.painter().vline(area.right(), area.y_range(), Stroke::new(1.0, Color32::from_rgb(18, 19, 20)));
    ui.painter().text(pos2(area.left() + 14.0, ruler.center().y), Align2::LEFT_CENTER, clock(ed.t, p.fps), bold(13.0), TEXT);
    let clip = Rect::from_min_max(pos2(area.left(), ruler.bottom()), area.max);
    let m = ed.player.meters();
    let live = ed.player.playing();
    for i in 0..ed.line.rows.len() {
        let row = ed.line.rows[i];
        let r = ed.line.row_rect(i);
        let r = Rect::from_min_max(pos2(area.left() + 4.0, r.top()), pos2(area.right() - 1.0, r.bottom()));
        if r.bottom() < clip.top() || r.top() > clip.bottom() { continue; }
        let Some(t) = p.track(row.track).cloned() else { continue };
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt(("head", t.id)).max_rect(r));
        u.set_clip_rect(clip);
        let resp = u.interact(r, Eid::unique(("head", t.id)), Sense::click());
        let on = ed.spot == Spot::Track(t.id);
        let h = motion::ease(u.ctx(), resp.id, resp.hovered() || on, 0.12);
        u.painter().rect_filled(r, 6.0, if on { RAISED } else { RAISED.gamma_multiply(0.35 + 0.3 * h) });
        let n = if row.sound { p.sounds.iter().position(|x| x.id == t.id) } else { p.pictures.iter().position(|x| x.id == t.id) }.unwrap_or(0) + 1;
        let first = t.clips.iter().find(|c| !c.name.is_empty()).map(|c| c.name.clone()).filter(|_| row.sound);
        let name = if !t.name.is_empty() { t.name.clone() } else if let Some(f) = first { f } else { format!("{} {n}", if row.sound { tr("Sound") } else { tr("Picture") }) };
        let name = shorten(&u, &name, 64.0, 12.0);
        u.painter().text(pos2(r.left() + 9.0, if row.h > 40.0 { r.top() + 14.0 } else { r.center().y }), Align2::LEFT_CENTER, name, if on { bold(12.0) } else { font(12.0) }, if t.on { TEXT } else { DIM });
        // The buttons show when they are wanted or when they do something.
        let y = if row.h > 40.0 { r.top() + 14.0 } else { r.center().y };
        let mut x = r.right() - 13.0;
        let mut b = |u: &mut Ui, id: u8, i: Icon, on: bool, always: bool, c: Color32, tip: &str| { let q = Rect::from_center_size(pos2(x, y), Vec2::splat(20.0)); x -= 20.0; if !on && !always && !resp.contains_pointer() { return false; } let s = u.interact(q, Eid::unique(("head", t.id, id)), Sense::click()).on_hover_text(tip); u.painter().rect_filled(q, 6.0, HOVER.gamma_multiply(if s.hovered() { 1.0 } else { 0.0 })); i.live(u.painter(), &s, q.center(), 14.0, on, if on { c } else { DIM }); s.clicked() };
        let id = t.id;
        let mut act: Option<(&'static str, Box<dyn FnOnce(&mut Track)>)> = None;
        if row.sound { if b(&mut u, 0, if t.on { VOLUME } else { MUTE }, !t.on, true, WARN, if t.on { tr("Mute") } else { tr("Let it be heard") }) { act = Some((tr("Mute"), Box::new(|t| t.on = !t.on))); } }
        else if b(&mut u, 0, if t.on { EYE } else { EYE_OFF }, !t.on, true, WARN, if t.on { tr("Hide") } else { tr("Show") }) { act = Some((tr("Show or hide"), Box::new(|t| t.on = !t.on))); }
        if b(&mut u, 1, if t.locked { LOCK } else { UNLOCK }, t.locked, false, TEXT, if t.locked { tr("Unlock") } else { tr("Lock: nothing on it can be moved") }) { act = Some((tr("Lock"), Box::new(|t| t.locked = !t.locked))); }
        if b(&mut u, 2, HEADPHONES, t.solo, false, HEAD, tr("Only this one")) { act = Some((tr("Only this one"), Box::new(|t| t.solo = !t.solo))); }
        if let Some((n, f)) = act { ed.change(n, None, |p| if let Some(t) = p.track_mut(id) { f(t) }); }
        if row.sound && row.h > 40.0 {
            // How loud it is right now.
            let v = m.tracks.get(&t.id).copied().unwrap_or_default();
            let w = r.width() - 22.0;
            for (k, v) in v.iter().enumerate() { let y = r.top() + 29.0 + k as f32 * 5.0; let bar = Rect::from_min_size(pos2(r.left() + 9.0, y), vec2(w, 3.0)); u.painter().rect_filled(bar, 1.5, Color32::from_black_alpha(90)); let d = (20.0 * v.max(1e-4).log10() + 54.0) / 54.0; if live && d > 0.0 { let d = d.min(1.0); u.painter().rect_filled(Rect::from_min_size(bar.min, vec2(w * d, 3.0)), 1.5, if *v > 0.98 { REC } else if *v > 0.7 { WARN } else { GOOD }); } }
            if t.duck > 0.0 || t.speech { let s = if t.speech { MIC } else { MUSIC }; s.paint(u.painter(), pos2(r.left() + 84.0, r.top() + 14.0), 12.0, false, DIM); }
        }
        if resp.clicked() { ed.sel.clear(); ed.keys.clear(); ed.spot = Spot::Track(t.id); }
        if resp.double_clicked() { ed.sel = t.clips.iter().map(|c| c.id).collect(); ed.spot = Spot::None; }
        egui::Popup::context_menu(&resp).frame(card().inner_margin(6)).show(|ui| {
            ui.set_width(210.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            let now = ed.set.tall.iter().find(|x| x.0 == id).map_or(1, |x| x.1);
            let mut k = now;
            if pick(ui, &mut k, &[(0, tr("Low")), (1, tr("Middle")), (2, tr("High"))], 210.0) { ed.set.tall.retain(|x| x.0 != id); if k != 1 { ed.set.tall.push((id, k)); } }
            ui.add_space(4.0);
            if item(ui, Some(PLUS), if row.sound { tr("New track below") } else { tr("New track above") }, "").clicked() { ed.change(tr("New track"), None, |p| { let at = if row.sound { p.sounds.iter() } else { p.pictures.iter() }.position(|t| t.id == id).map_or(0, |i| i + 1); let new = p.add_track(row.sound, at); let n = at + 1; if let Some(t) = p.track_mut(new) { t.name = format!("{} {n}", if row.sound { tr("Sound") } else { tr("Picture") }); } }); ui.close(); }
            if item(ui, Some(TRASH), tr("Delete this track"), "").clicked() { ed.change(tr("Delete track"), None, |p| p.remove_track(id)); ui.close(); }
        });
    }
}

fn tools(ui: &mut Ui, ed: &mut Editor, area: Rect) {
    let mut u = ui.new_child(egui::UiBuilder::new().id_salt("tools").max_rect(area.shrink2(vec2(10.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    u.spacing_mut().item_spacing.x = 2.0;
    let some = !ed.sel.is_empty();
    let sep = |u: &mut Ui| { let (r, _) = u.allocate_exact_size(vec2(13.0, 20.0), Sense::hover()); u.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, HOVER)); };
    if tool(&mut u, SCISSORS, false, 30.0, &format!("{}\nS", tr("Cut at the playhead"))).clicked() { ed.split(); }
    if tool(&mut u, TO_LEFT, false, 30.0, &format!("{}\nQ", tr("Cut off everything before the playhead"))).clicked() { ed.trim_to(true); }
    if tool(&mut u, TO_RIGHT, false, 30.0, &format!("{}\nW", tr("Cut off everything after the playhead"))).clicked() { ed.trim_to(false); }
    sep(&mut u);
    let can = some || !ed.keys.is_empty() || !matches!(ed.spot, Spot::None | Spot::Track(_));
    if u.add_enabled_ui(can, |u| tool(u, TRASH, false, 30.0, &format!("{}\nDelete", tr("Delete")))).inner.clicked() { ed.delete(false); }
    if u.add_enabled_ui(some, |u| tool(u, CLOSE_GAP, false, 30.0, &format!("{}\nShift+Delete", tr("Delete and close the gap")))).inner.clicked() { ed.delete(true); }
    if u.add_enabled_ui(some, |u| tool(u, if ed.first().is_some_and(|c| c.link != 0) { UNLINK } else { LINK }, false, 30.0, &format!("{}\nCtrl+L", if ed.first().is_some_and(|c| c.link != 0) { tr("Let picture and sound go apart") } else { tr("Tie the chosen clips together") }))).inner.clicked() { ed.link(); }
    sep(&mut u);
    if tool(&mut u, MARK, false, 30.0, &format!("{}\nM", tr("Set a mark at the playhead"))).clicked() { ed.mark(); }
    // What the keys do to the thing that is being pulled.
    if let Some(d) = &ed.line.drag {
        let s = match d { Drag::Move { .. } => tr("Ctrl makes room for it, Alt makes a copy"), Drag::Edge { how: How::Trim, .. } => tr("Ctrl closes the gap, Alt moves the cut between two clips"), _ => "" };
        if !s.is_empty() { u.add_space(12.0); u.label(egui::RichText::new(s).font(font(12.0)).color(DIM)); }
    }
    let mut r = ui.new_child(egui::UiBuilder::new().id_salt("tools-right").max_rect(area.shrink2(vec2(10.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    r.spacing_mut().item_spacing.x = 2.0;
    if tool(&mut r, FIT, false, 30.0, &format!("{}\nCtrl+0", tr("Show all of it"))).clicked() { ed.line.fit = true; }
    if tool(&mut r, ZOOM_IN, false, 30.0, &format!("{}\n+ / Ctrl++", tr("Zoom in"))).clicked() { ed.line.zoom_by(1.5); }
    let (s, resp) = r.allocate_exact_size(vec2(110.0, 24.0), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, tr("Timeline zoom")));
    let resp = resp.on_hover_text(format!("{} · {:.0} px/s", tr("Timeline zoom"), ed.line.goal));
    let k = ((ed.line.goal.ln() - 0.2f64.ln()) / (6000f64.ln() - 0.2f64.ln())) as f32;
    if let Some(q) = resp.interact_pointer_pos() && (resp.dragged() || resp.clicked()) { let u = ((q.x - s.left()) / s.width()).clamp(0.0, 1.0) as f64; ed.line.goal = (0.2f64.ln() + u * (6000f64.ln() - 0.2f64.ln())).exp(); }
    let h = motion::ease(r.ctx(), resp.id, resp.hovered() || resp.dragged(), 0.12);
    r.painter().rect_filled(Rect::from_center_size(s.center(), vec2(s.width(), 3.0)), 2.0, HOVER);
    r.painter().rect_filled(Rect::from_min_max(pos2(s.left(), s.center().y - 1.5), pos2(s.left() + s.width() * k, s.center().y + 1.5)), 2.0, DIM);
    r.painter().circle_filled(pos2(s.left() + s.width() * k, s.center().y), 5.5 + 1.2 * h, ON);
    if tool(&mut r, ZOOM_OUT, false, 30.0, &format!("{}\n− / Ctrl+−", tr("Zoom out"))).clicked() { ed.line.zoom_by(1.0 / 1.5); }
    sep(&mut r);
    if tool(&mut r, MAGNET, ed.set.snap, 30.0, &format!("{}\nN", tr("Clips snap to each other"))).clicked() { ed.set.snap = !ed.set.snap; }
}
