//! The panel on the right: everything that can be set on what is chosen. Every number has a diamond that gives it keys.
use super::*;
use crate::ui::icons::*;
use egui::{Color32, Sense, Stroke, StrokeKind, Ui, Vec2};
use outtake_core::fx::{Def, Kind};

const W: f32 = SIDE - 28.0;
pub fn show(ui: &mut Ui, ed: &mut Editor) {
    let r = ui.max_rect();
    ui.painter().rect_filled(r, 0.0, PANEL);
    ui.painter().vline(r.left(), r.y_range(), Stroke::new(1.0, LINE));
    let what = if let Some(c) = ed.first() { c.id } else { match ed.spot { Spot::Cut(c) => c ^ 1 << 50, Spot::Track(t) => t ^ 1 << 51, Spot::Mark(m) => m as u64 ^ 1 << 52, Spot::None => 0 } };
    let k = motion::enter(ui.ctx(), Eid::unique(("inspect", what)), 0.0, 0.18);
    let mut u = ui.new_child(egui::UiBuilder::new().id_salt("body").max_rect(Rect::from_min_max(r.min + vec2(14.0, 0.0), r.max - vec2(6.0, 0.0)).translate(vec2(8.0 * (1.0 - k), 0.0))));
    u.set_opacity(k);
    egui::ScrollArea::vertical().id_salt(what).auto_shrink([false, false]).show(&mut u, |ui| {
        ui.set_width(W);
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        ui.add_space(12.0);
        if let Some(c) = ed.first() { clip(ui, ed, &c); }
        else { match ed.spot.clone() { Spot::Cut(c) => cut(ui, ed, c), Spot::Track(t) => track(ui, ed, t), Spot::Mark(m) => mark(ui, ed, m), Spot::None => project(ui, ed) } }
        ui.add_space(40.0);
    });
}

// ---- controls ----

fn section(ui: &mut Ui, id: &str, name: &str, open: bool, f: impl FnOnce(&mut Ui)) {
    let id = Eid::unique(("section", id));
    let mut on: bool = ui.data(|d| d.get_temp(id)).unwrap_or(open);
    ui.add_space(6.0);
    let (r, resp) = ui.allocate_exact_size(vec2(W, 26.0), Sense::click());
    if resp.clicked() { on = !on; ui.data_mut(|d| d.insert_temp(id, on)); }
    let k = motion::ease(ui.ctx(), id.with("k"), on, 0.16);
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, name, bold(13.0), TEXT);
    let c = r.right_center() - vec2(9.0, 0.0);
    // The arrow turns.
    let a = (k - 1.0) * std::f32::consts::FRAC_PI_2;
    let q = |x: f32, y: f32| c + vec2(x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos());
    ui.painter().add(egui::Shape::line(vec![q(-4.0, -2.0), q(0.0, 2.0), q(4.0, -2.0)], Stroke::new(1.6, if resp.hovered() { TEXT } else { DIM })));
    if k > 0.0 { ui.scope(|ui| { ui.set_opacity(k); f(ui); }); }
    let (r, _) = ui.allocate_exact_size(vec2(W, 7.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, LINE));
}
pub struct Spec<'a> { pub name: &'a str, pub min: f32, pub max: f32, /// The bar and the hand go this far, typing goes further.
    pub from: f32, pub to: f32, pub show: &'a dyn Fn(f32) -> String, /// What a typed number is divided by.
    pub per: f32, pub def: f32 }
/// A number that can be pulled, typed and reset with the right button.
pub fn knob(ui: &mut Ui, id: Eid, w: f32, v: f32, s: &Spec) -> Option<f32> {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    let resp = resp.union(ui.interact(r, id, Sense::click_and_drag()));
    let edit = id.with("text");
    let typing: Option<String> = ui.data(|d| d.get_temp(edit));
    if let Some(mut t) = typing {
        ui.painter().rect_filled(r, 8.0, RAISED);
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, DIM), StrokeKind::Inside);
        let e = ui.put(r.shrink2(vec2(9.0, 5.0)), egui::TextEdit::singleline(&mut t).frame(egui::Frame::NONE).font(bold(12.5)));
        if !e.has_focus() && !e.lost_focus() { e.request_focus(); }
        if e.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(edit));
            if ui.input(|i| i.key_pressed(Key::Escape)) { return None; }
            let n: String = t.replace(',', ".").chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
            return n.parse::<f32>().ok().map(|x| (x / s.per).clamp(s.min, s.max));
        }
        ui.data_mut(|d| d.insert_temp(edit, t));
        return None;
    }
    let mut out = None;
    if resp.dragged() && !resp.double_clicked() {
        let d = resp.drag_delta().x;
        let slow = if ui.input(|i| i.modifiers.shift) { 0.1 } else { 1.0 };
        // What was pulled too little to show is remembered.
        let raw = id.with("raw");
        let at: f32 = if resp.drag_started() { v } else { ui.data(|x| x.get_temp(raw)).unwrap_or(v) };
        let n = at + d / w * (s.to - s.from) * slow;
        ui.data_mut(|x| x.insert_temp(raw, n));
        if d != 0.0 { out = Some(n.clamp(s.min.max(s.from.min(v)), s.max.min(s.to.max(v)))); }
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if resp.clicked() { ui.data_mut(|d| d.insert_temp(edit, (s.show)(v).chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect::<String>())); }
    if resp.secondary_clicked() { out = Some(s.def); }
    let hot = motion::ease(ui.ctx(), id.with("h"), resp.hovered() || resp.dragged(), 0.12);
    ui.painter().rect_filled(r, 8.0, RAISED);
    let at = |v: f32| r.left() + r.width() * ((v - s.from) / (s.to - s.from)).clamp(0.0, 1.0);
    // The bar grows from zero, wherever that is.
    let zero = if s.from < 0.0 && s.to > 0.0 { 0.0 } else { s.from };
    let (a, b) = (at(zero.min(v)), at(zero.max(v)));
    if b - a > 0.5 { ui.painter().with_clip_rect(Rect::from_min_max(pos2(a, r.top()), pos2(b, r.bottom())).intersect(ui.clip_rect())).rect_filled(r, 8.0, HOVER.lerp_to_gamma(Color32::from_rgb(72, 77, 82), hot)); }
    if s.from < 0.0 && s.to > 0.0 { ui.painter().vline(at(0.0), egui::Rangef::new(r.bottom() - 5.0, r.bottom() - 1.0), Stroke::new(1.0, FAINT)); }
    if hot > 0.0 { ui.painter().vline(at(v), r.shrink(7.0).y_range(), Stroke::new(1.6, ON.gamma_multiply(hot))); }
    let g = ui.painter().layout_no_wrap((s.show)(v), bold(12.0), TEXT);
    let room = r.width() - g.size().x - 24.0;
    let name = library::shorten(ui, s.name, room, 12.0);
    ui.painter().text(pos2(r.left() + 9.0, r.center().y), Align2::LEFT_CENTER, name, font(12.0), DIM.lerp_to_gamma(TEXT, hot * 0.6));
    ui.painter().galley(pos2(r.right() - 9.0 - g.size().x, r.center().y - g.size().y * 0.5), g, TEXT);
    resp.widget_info(|| egui::WidgetInfo::slider(true, v as f64, s.name));
    out
}
/// A number of a clip, with its diamond.
fn row(ui: &mut Ui, ed: &mut Editor, c: &Clip, prop: Prop, s: &Spec) {
    let Some(a) = c.anim(prop) else { return };
    let l = (ed.t - c.at).clamp(0, c.long);
    let v = a.at(l);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let id = Eid::unique(("row", c.id, prop));
        if let Some(n) = knob(ui, id, W - 26.0, v, s) { set(ed, c, prop, n, s.name); }
        diamond(ui, ed, c, prop, l);
    });
    if a.moves() && ed.aim == Some(Aim { clip: c.id, prop }) { curve(ui, ed, c, prop, s); }
}
/// All chosen clips of the same kind follow, by the same amount.
fn set(ed: &mut Editor, c: &Clip, prop: Prop, v: f32, name: &str) {
    let ids = ed.sel.clone();
    let t = ed.t;
    let was = c.anim(prop).map_or(0.0, |a| a.at((t - c.at).clamp(0, c.long)));
    let sound = c.is_sound();
    ed.change(name, Some(key((c.id, prop))), |p| {
        for id in ids {
            let Some(o) = p.clip_mut(id) else { continue };
            if o.id != c.id && (o.is_sound() != sound || matches!(prop, Prop::Fx(..) | Prop::Mask(..))) { continue; }
            let l = (t - o.at).clamp(0, o.long);
            if let Some(a) = o.anim_mut(prop) { let n = if id == c.id { v } else { a.at(l) + v - was }; a.set(l, n); }
        }
        if prop == Prop::Speed { p.fit_speed(c.id); }
    });
}
fn diamond(ui: &mut Ui, ed: &mut Editor, c: &Clip, prop: Prop, l: T) {
    let a = c.anim(prop).unwrap();
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 28.0), Sense::click());
    let half = ed.p().fps.one() / 2;
    let here = a.near(l, half);
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    let k = motion::ease(ui.ctx(), resp.id.with("on"), here.is_some(), 0.16);
    let s = 5.4 + 1.0 * h + 0.8 * k;
    let q = r.center();
    let v = vec![q + vec2(0.0, -s), q + vec2(s, 0.0), q + vec2(0.0, s), q + vec2(-s, 0.0)];
    let col = if a.moves() { HEAD } else { FAINT.lerp_to_gamma(TEXT, h) };
    ui.painter().add(egui::Shape::convex_polygon(v, col.gamma_multiply(k), Stroke::new(1.4, col)));
    let id = Aim { clip: c.id, prop };
    if resp.clicked() {
        let name = if here.is_some() { tr("Remove key") } else { tr("Add key") };
        ed.edit(name, c.id, None, |c| if let Some(a) = c.anim_mut(prop) { match a.near(l, half) { Some(i) => a.remove(i), None => { let v = a.at(l); a.key(l, v); } } });
        ed.aim = Some(id);
    }
    if resp.secondary_clicked() { ed.aim = if ed.aim == Some(id) { None } else { Some(id) }; }
    resp.on_hover_text(if here.is_some() { tr("Remove the key here\nRight click shows its curve") } else if a.moves() { tr("Set a key here\nRight click shows its curve") } else { tr("Let it change over time: set the first key, move on, change the number") });
}
/// The way a number goes over the length of its clip. Keys and the handles between them can be pulled.
fn curve(ui: &mut Ui, ed: &mut Editor, c: &Clip, prop: Prop, s: &Spec) {
    let a = c.anim(prop).unwrap().clone();
    let (r, resp) = ui.allocate_exact_size(vec2(W, 132.0), Sense::click_and_drag());
    ui.painter().rect_filled(r, 9.0, STAGE);
    let b = Rect::from_min_max(r.min + vec2(12.0, 14.0), r.max - vec2(12.0, 14.0));
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for k in &a.keys { lo = lo.min(k.v); hi = hi.max(k.v); }
    let pad = ((hi - lo) * 0.18).max((s.to - s.from) * 0.03);
    let (lo, hi) = (lo - pad, hi + pad);
    let id = Eid::unique(("curve", c.id, prop));
    // While something is pulled the scale stands still.
    let (lo, hi) = if resp.dragged() { ui.data(|d| d.get_temp::<(f32, f32)>(id.with("scale"))).unwrap_or((lo, hi)) } else { ui.data_mut(|d| d.insert_temp(id.with("scale"), (lo, hi))); (lo, hi) };
    let x = |t: T| b.left() + b.width() * (t as f64 / c.long.max(1) as f64) as f32;
    let y = |v: f32| b.bottom() - b.height() * (v - lo) / (hi - lo).max(1e-6);
    let to_t = |x: f32| (((x - b.left()) / b.width()) as f64 * c.long as f64) as T;
    let to_v = |y: f32| lo + (b.bottom() - y) / b.height() * (hi - lo);
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    for i in 0..=4 { p.hline(b.x_range(), b.top() + b.height() * i as f32 / 4.0, Stroke::new(1.0, RAISED.gamma_multiply(0.6))); }
    let l = (ed.t - c.at).clamp(0, c.long);
    p.vline(x(l), r.y_range(), Stroke::new(1.2, HEAD.gamma_multiply(0.8)));
    let pts: Vec<Pos2> = (0..=120).map(|i| { let t = c.long * i / 120; pos2(x(t), y(a.at(t))) }).collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.0, ON)));
    // Which way the pointer is on: its handles show.
    let q = ui.input(|i| i.pointer.latest_pos()).unwrap_or(Pos2::ZERO);
    let seg = a.keys.partition_point(|k| k.t <= to_t(q.x)).checked_sub(1).filter(|i| i + 1 < a.keys.len());
    let sel_id = id.with("seg");
    let mut now: Option<usize> = ui.data(|d| d.get_temp(sel_id)).unwrap_or((a.keys.len() > 1).then_some(0));
    if now.is_some_and(|n| n + 1 >= a.keys.len()) { now = (a.keys.len() > 1).then_some(0); }
    let mut spots: Vec<(Pos2, usize, u8)> = a.keys.iter().enumerate().map(|(i, k)| (pos2(x(k.t), y(k.v)), i, 0)).collect();
    if let Some(n) = now && let Some(h) = a.keys[n].ease.handles() {
        let (k0, k1) = (a.keys[n], a.keys[n + 1]);
        let at = |hx: f32, hy: f32| pos2(x(k0.t) + (x(k1.t) - x(k0.t)) * hx, y(k0.v + (k1.v - k0.v) * hy));
        for (i, (from, to)) in [(pos2(x(k0.t), y(k0.v)), at(h[0], h[1])), (pos2(x(k1.t), y(k1.v)), at(h[2], h[3]))].into_iter().enumerate() { p.line_segment([from, to], Stroke::new(1.0, WORDS)); p.circle_filled(to, 4.0, WORDS); spots.push((to, n, 1 + i as u8)); }
    }
    for (i, k) in a.keys.iter().enumerate() { let q = pos2(x(k.t), y(k.v)); let s = 5.0; let on = ed.keys.contains(&(c.id, k.t)); p.add(egui::Shape::convex_polygon(vec![q + vec2(0.0, -s), q + vec2(s, 0.0), q + vec2(0.0, s), q + vec2(-s, 0.0)], if on { HEAD } else { ON }, Stroke::new(1.0, Color32::BLACK))); let _ = i; }
    let drag = id.with("drag");
    if resp.drag_started() && let Some(o) = ui.input(|i| i.pointer.press_origin()) { let g = spots.iter().filter(|s| s.0.distance(o) < 10.0).min_by(|a, b| a.0.distance(o).total_cmp(&b.0.distance(o))).map(|s| (s.1, s.2)); ui.data_mut(|d| match g { Some(g) => { d.insert_temp(drag, g); } None => { d.remove::<(usize, u8)>(drag); } }); if let Some((i, 0)) = g { ed.keys = vec![(c.id, a.keys[i].t)]; } }
    if resp.clicked() { if let Some(k) = a.keys.iter().find(|k| pos2(x(k.t), y(k.v)).distance(q) < 10.0) { ed.keys = vec![(c.id, k.t)]; ed.go(c.at + k.t); } else if let Some(s) = seg { now = Some(s); } }
    if resp.double_clicked() { let t = ed.p().fps.snap(to_t(q.x)).clamp(0, c.long); ed.edit(tr("Add key"), c.id, None, |c| if let Some(a) = c.anim_mut(prop) { a.cut(t); let v = a.at(t); a.key(t, v); }); }
    if resp.dragged() && let Some((i, kind)) = ui.data(|d| d.get_temp::<(usize, u8)>(drag)) && i < a.keys.len() {
        let one = ed.p().fps.one();
        let fps = ed.p().fps;
        let mut to = None;
        ed.edit(tr("Curve"), c.id, Some(key((c.id, prop, "curve"))), |c| if let Some(a) = c.anim_mut(prop) {
            if kind == 0 {
                let (min, max) = (if i > 0 { a.keys[i - 1].t + one } else { 0 }, a.keys.get(i + 1).map_or(c_long(&a.keys, i), |k| k.t - one));
                let t = fps.snap(to_t(q.x)).clamp(min, max.max(min));
                a.keys[i].t = t;
                a.keys[i].v = to_v(q.y).clamp(s.min, s.max);
                to = Some(t);
            } else {
                let (k0, k1) = (a.keys[i], a.keys[i + 1]);
                let u = ((q.x - x(k0.t)) / (x(k1.t) - x(k0.t)).max(1.0)).clamp(0.0, 1.0);
                let w = if (k1.v - k0.v).abs() < 1e-6 { 0.5 } else { ((to_v(q.y) - k0.v) / (k1.v - k0.v)).clamp(-2.0, 3.0) };
                let mut h = a.keys[i].ease.handles().unwrap_or([0.33, 0.33, 0.67, 0.67]);
                if kind == 1 { (h[0], h[1]) = (u, w); } else { (h[2], h[3]) = (u, w); }
                a.keys[i].ease = Ease::Curve(h);
            }
        });
        if let Some(t) = to { ed.keys = vec![(c.id, t.min(c.long))]; }
    }
    ui.data_mut(|d| d.insert_temp(sel_id, now));
    // Ready-made ways for the part that is chosen.
    if let Some(n) = now {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = (W - 4.0 * 7.0) / 8.0;
            for e in Ease::ALL {
                let on = a.keys[n].ease == e;
                let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
                let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
                ui.painter().rect_filled(r, 7.0, if on { ON } else { RAISED.lerp_to_gamma(HOVER, h) });
                let i = r.shrink2(vec2(6.0, 8.0));
                let v: Vec<Pos2> = (0..=24).map(|k| { let u = k as f32 / 24.0; pos2(i.left() + i.width() * u, i.bottom() - i.height() * e.at(u)) }).collect();
                ui.painter().add(egui::Shape::line(v, Stroke::new(1.5, if on { ON_TEXT } else { TEXT })));
                if resp.on_hover_text(tr(timeline::ease_name(e))).clicked() { ed.edit(tr("Curve"), c.id, None, |c| if let Some(a) = c.anim_mut(prop) && n < a.keys.len() { a.keys[n].ease = e }); }
            }
        });
    }
    ui.add_space(4.0);
}
fn c_long(_: &[outtake_core::Key], _: usize) -> T { T::MAX / 8 }

pub fn pct(v: f32) -> String { format!("{:.0}%", v * 100.0) }
fn deg(v: f32) -> String { format!("{:.1}°", (v * 10.0).round() / 10.0 + 0.0).replace(".0°", "°") }
fn px(v: f32) -> String { format!("{:.0}", v) }
fn time(v: f32) -> String { format!("{v:.2} s") }
fn spec<'a>(name: &'a str, from: f32, to: f32, show: &'a dyn Fn(f32) -> String, def: f32) -> Spec<'a> { Spec { name, min: from, max: to, from, to, show, per: 1.0, def } }
/// A number without keys, for other panels.
pub fn free(ui: &mut Ui, id: Eid, w: f32, v: f32, name: &str, from: f32, to: f32, def: f32, show: &dyn Fn(f32) -> String) -> Option<f32> { knob(ui, id, w, v, &spec(name, from, to, show, def)) }
/// A number without keys.
fn plain(ui: &mut Ui, id: impl std::hash::Hash, v: f32, s: &Spec) -> Option<f32> { knob(ui, Eid::unique(("plain", key(id))), W, v, s) }

// ---- a clip ----

fn header(ui: &mut Ui, i: Icon, c: Color32, name: &str, about: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(W, 40.0), Sense::hover());
    let b = Rect::from_min_size(r.min + vec2(0.0, 2.0), Vec2::splat(36.0));
    ui.painter().rect_filled(b, 10.0, c);
    i.paint(ui.painter(), b.center(), 18.0, true, ink(c));
    let s = library::shorten(ui, name, W - 50.0, 14.0);
    ui.painter().text(pos2(r.left() + 46.0, r.top() + 12.0), Align2::LEFT_CENTER, s, bold(14.0), TEXT);
    ui.painter().text(pos2(r.left() + 46.0, r.top() + 30.0), Align2::LEFT_CENTER, about, font(12.0), DIM);
}
fn clip(ui: &mut Ui, ed: &mut Editor, c: &Arc<Clip>) {
    let p = ed.p().clone();
    let icon = match c.what { What::Film { .. } => FILM, What::Image { .. } => IMAGE, What::Text(_) => TYPE, What::Shape(_) => SHAPES, What::Adjust => LAYERS, What::Sound { .. } => MUSIC, What::Keys { .. } => KEYBOARD };
    let n = ed.sel.len();
    let about = if n > p.tied(&[c.id]).len() { format!("{n} {}", tr("clips chosen")) } else { format!("{:.2} s", secs(c.long)) };
    header(ui, icon, tape(c), &label(c, &p), &about);
    if crate::plans::is_hole(&p, c) { ui.add_space(4.0); note(ui, tr("Drop a clip here, or")); if button_w(ui, Some(FILM), tr("Choose a clip for this place"), true, Some(W)).clicked() { ed.pick(Pick::Media(Goal::Fill(c.id))); } ui.add_space(4.0); }
    match &c.what { What::Text(x) => text(ui, ed, c, x), What::Shape(s) => shape(ui, ed, c, s), What::Keys { style, .. } => { let mut s = *style; ui.add_space(4.0); if pick(ui, &mut s, &[(0, tr("Dark")), (1, tr("Light"))], W) { ed.edit(tr("Style"), c.id, None, |c| if let What::Keys { style, .. } = &mut c.what { *style = s }); } } _ => {} }
    if c.is_sound() { sound(ui, ed, c); }
    else {
        if !matches!(c.what, What::Adjust) { place(ui, ed, c); }
        else { section(ui, "see", tr("Strength"), true, |ui| row(ui, ed, c, Prop::See, &Spec { per: 100.0, ..spec(tr("Visible"), 0.0, 1.0, &pct, 1.0) })); }
        effects(ui, ed, c, false);
        if !matches!(c.what, What::Adjust) { moves(ui, ed, c); }
        masks(ui, ed, c);
    }
    if c.what.runs() { pace(ui, ed, c); }
    if matches!(c.what, What::Film { .. }) && let Some(s) = p.clips().find(|x| x.link != 0 && x.link == c.link && x.is_sound()).cloned() { sound(ui, ed, &s); }
    if !matches!(c.what, What::Adjust) && !c.is_sound() { blend(ui, ed, c); }
}
fn place(ui: &mut Ui, ed: &mut Editor, c: &Clip) {
    let p = ed.p().clone();
    let h = p.h as f32;
    section(ui, "place", tr("Position and size"), true, |ui| {
        row(ui, ed, c, Prop::Size, &Spec { per: 100.0, min: 0.0, max: 50.0, ..spec(tr("Size"), 0.0, 3.0, &pct, 1.0) });
        let show = |v: f32| px(v * h);
        let wide = p.w as f32 / h;
        row(ui, ed, c, Prop::X, &Spec { per: h, min: -20.0, max: 20.0, ..spec(tr("Across"), -wide, wide, &show, 0.0) });
        row(ui, ed, c, Prop::Y, &Spec { per: h, min: -20.0, max: 20.0, ..spec(tr("Down"), -1.0, 1.0, &show, 0.0) });
        row(ui, ed, c, Prop::Turn, &Spec { min: -36000.0, max: 36000.0, ..spec(tr("Turn"), -180.0, 180.0, &deg, 0.0) });
        row(ui, ed, c, Prop::See, &Spec { per: 100.0, ..spec(tr("Visible"), 0.0, 1.0, &pct, 1.0) });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let fill = |c: &Clip, p: &Project| { let m = c.what.media().and_then(|m| p.media(m))?; if m.w == 0 { return None; } let (a, b) = (m.w as f32 / m.h as f32, p.w as f32 / p.h as f32); Some((a / b).max(b / a)) };
            if let Some(k) = fill(c, &p) && k > 1.01 { if small(ui, FULL, false, tr("Fill the picture")).clicked() { ed.edit(tr("Fill the picture"), c.id, None, |c| { c.place = Place { size: k.into(), see: c.place.see.clone(), round: c.place.round.clone(), ..Default::default() } }); } if small(ui, FIT, false, tr("Fit into the picture")).clicked() { ed.edit(tr("Fit"), c.id, None, |c| { c.place = Place { see: c.place.see.clone(), round: c.place.round.clone(), ..Default::default() } }); } }
            if small(ui, MIRROR, false, tr("Mirror")).clicked() { let l = (ed.t - c.at).clamp(0, c.long); ed.edit(tr("Mirror"), c.id, None, |c| { let v = -c.place.w.at(l); c.place.w = v.into(); }); }
            if small(ui, CROSSHAIR, false, tr("Into the middle")).clicked() { ed.edit(tr("Into the middle"), c.id, None, |c| { c.place.x = 0.0.into(); c.place.y = 0.0.into(); }); }
            if small(ui, TARGET, ed.follow == Some(follow::Bind::Place(c.id)), tr("Follow something in the film")).clicked() { ed.aim_at(follow::Bind::Place(c.id)); }
            if c.place != Place::default() && small(ui, RESET, false, tr("As it was")).clicked() { ed.edit(tr("As it was"), c.id, None, |c| c.place = Place::default()); }
        });
    });
    if !matches!(c.what, What::Text(_) | What::Shape(_)) { section(ui, "crop", tr("Crop and corners"), false, |ui| {
        for (k, n) in [(Prop::Left, "Left"), (Prop::Right, "Right"), (Prop::Top, "Top"), (Prop::Bottom, "Bottom")] { row(ui, ed, c, k, &Spec { per: 100.0, ..spec(tr(n), 0.0, 1.0, &pct, 0.0) }); }
        row(ui, ed, c, Prop::Round, &Spec { per: 100.0, ..spec(tr("Round corners"), 0.0, 1.0, &pct, 0.0) });
    }); }
}
fn pace(ui: &mut Ui, ed: &mut Editor, c: &Clip) {
    section(ui, "speed", tr("Speed"), !c.is_sound(), |ui| {
        let show = |v: f32| format!("{}×", (v * 100.0).round() / 100.0);
        if c.speed.moves() { row(ui, ed, c, Prop::Speed, &Spec { min: 0.0, max: 100.0, ..spec(tr("Speed"), 0.0, 4.0, &show, 1.0) }); }
        else {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if let Some(v) = knob(ui, Eid::unique(("speed", c.id)), W - 26.0, c.speed.v, &Spec { min: 0.05, max: 100.0, ..spec(tr("Speed"), 0.0, 4.0, &show, 1.0) }) { speed(ed, c, v.max(0.05), true); }
                diamond(ui, ed, c, Prop::Speed, (ed.t - c.at).clamp(0, c.long));
            });
            ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 4.0; let all = [0.25f32, 0.5, 1.0, 2.0, 4.0, 8.0]; let w = (W - 4.0 * 5.0) / 6.0; for v in all { let on = (c.speed.v - v).abs() < 0.005; if button_w(ui, None, &format!("{v}×"), on, Some(w)).clicked() { speed(ed, c, v, false); } } });
        }
        let ids = ed.sel.clone();
        let mut b = c.back;
        if toggle(ui, &mut b, tr("Backwards")).changed() { ed.change(tr("Backwards"), None, |p| for i in p.tied(&ids) { if let Some(c) = p.clip_mut(i) && c.what.runs() { c.back = b } }); }
        let mut k = c.pitch;
        if c.is_sound() || ed.p().clips().any(|x| x.link != 0 && x.link == c.link && x.is_sound()) { if toggle(ui, &mut k, tr("Voices keep their height")).changed() { ed.change(tr("Voices keep their height"), None, |p| for i in p.tied(&ids) { if let Some(c) = p.clip_mut(i) { c.pitch = k } }); } }
        if !c.is_sound() && button_w(ui, Some(TIMER), tr("Freeze this picture"), false, Some(W)).on_hover_text(tr("Holds the picture under the playhead for two seconds")).clicked() { freeze(ed, c); }
    });
}
fn speed(ed: &mut Editor, c: &Clip, v: f32, live: bool) { let ids: Vec<Id> = { let p = ed.p(); let t = p.tied(&[c.id]); ed.sel.iter().copied().chain(t).filter(|i| p.clip(*i).is_some_and(|c| c.what.runs())).collect() }; ed.change(tr("Speed"), live.then(|| key((c.id, "speed"))), |p| p.pace(&ids, v)); }
/// Cuts the clip and puts a still in between.
fn freeze(ed: &mut Editor, c: &Clip) {
    let t = ed.p().fps.snap(ed.t);
    if t <= c.at || t >= c.end() { ed.say(tr("Put the playhead on the clip first"), false); return; }
    let id = c.id;
    ed.change(tr("Freeze this picture"), None, |p| {
        let from = p.clip(id).unwrap().source(t - p.clip(id).unwrap().at);
        let track = p.track_of(id).unwrap().id;
        p.open(t, 2 * SEC, &[track]);
        let n = p.id();
        let mut f = (**p.clip(id).unwrap()).clone();
        // The same picture, running so slowly that it stands.
        (f.id, f.at, f.long, f.from, f.speed, f.link, f.cut, f.enter, f.leave) = (n, t, 2 * SEC, from, Anim::new(0.0), 0, None, None, None);
        let l = t - c.at;
        f.each_anim(|a| if a.moves() { *a = Anim::new(a.at(l)); });
        f.speed = Anim::new(0.0);
        p.lay(f, Some(track));
    });
}
const MOVES: [Option<Move>; 16] = [None, Some(Move::Fade), Some(Move::Pop), Some(Move::Grow), Some(Move::Shrink), Some(Move::Left), Some(Move::Right), Some(Move::Up), Some(Move::Down), Some(Move::Drop), Some(Move::Slam), Some(Move::Swing), Some(Move::Spin), Some(Move::Roll), Some(Move::Blur), Some(Move::Flicker)];
fn move_pick(ui: &mut Ui, id: &str, name: &str, now: Option<Move>, all: &[Option<Move>]) -> Option<Option<Move>> {
    let mut out = None;
    let b = drop_row(ui, name, now.map_or(tr("None"), |m| tr(m.name())));
    popup(&b, W - 20.0, |ui| { ui.push_id(id, |ui| egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| { ui.spacing_mut().item_spacing.y = 1.0; for m in all { if item_on(ui, None, m.map_or(tr("None"), |m| tr(m.name())), "", *m == now).clicked() { out = Some(*m); ui.close(); } } })); });
    out
}
/// A row that opens a list.
fn drop_row(ui: &mut Ui, name: &str, now: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(W, 28.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(r, 8.0, RAISED.lerp_to_gamma(HOVER, h));
    ui.painter().text(pos2(r.left() + 9.0, r.center().y), Align2::LEFT_CENTER, name, font(12.0), DIM);
    let s = library::shorten(ui, now, W * 0.6, 12.0);
    ui.painter().text(pos2(r.right() - 24.0, r.center().y), Align2::RIGHT_CENTER, s, bold(12.0), TEXT);
    DOWN.live(ui.painter(), &resp, pos2(r.right() - 13.0, r.center().y), 12.0, false, DIM);
    resp
}
fn moves(ui: &mut Ui, ed: &mut Editor, c: &Clip) {
    section(ui, "moves", tr("Coming in and leaving"), false, |ui| {
        for (out, name, now) in [(false, "In", c.enter), (true, "Out", c.leave)] {
            if let Some(m) = move_pick(ui, name, tr(name), now.map(|n| n.0), &MOVES) { let long = now.map_or((SEC / 3).min(c.long / 2), |n| n.1); let ids = ed.sel.clone(); ed.change(tr(name), None, |p| for i in ids { if let Some(c) = p.clip_mut(i) && !c.is_sound() { let v = m.map(|m| (m, long.min(c.long / 2))); if out { c.leave = v } else { c.enter = v } } }); if m.is_some() { let t = if out { c.end() - long } else { c.at }; ed.go(t); ed.play(1.0); } }
            if let Some((m, d)) = now && let Some(v) = plain(ui, (c.id, name), secs(d) as f32, &Spec { max: secs(c.long) as f32, ..spec(tr("For"), 0.03, 2.0, &time, 0.33) }) { ed.edit(tr(name), c.id, Some(key((c.id, name))), |c| { let v = Some((m, from_secs(v as f64))); if out { c.leave = v } else { c.enter = v } }); }
        }
    });
}
fn blend(ui: &mut Ui, ed: &mut Editor, c: &Clip) {
    section(ui, "blend", tr("Blending"), false, |ui| {
        let b = drop_row(ui, tr("Mixes as"), tr(c.blend.name()));
        popup(&b, W - 20.0, |ui| { ui.spacing_mut().item_spacing.y = 1.0; for m in Blend::ALL { if item_on(ui, None, tr(m.name()), "", c.blend == m).clicked() { ed.edit(tr("Blending"), c.id, None, |c| c.blend = m); ui.close(); } } });
        if let Some(v) = plain(ui, (c.id, "smear"), c.smear, &Spec { per: 100.0, ..spec(tr("Blur by movement"), 0.0, 2.0, &pct, 0.0) }) { ed.edit(tr("Blur by movement"), c.id, Some(key((c.id, "smear"))), |c| c.smear = v); }
        if matches!(c.what, What::Film { .. } | What::Image { .. }) { let mut h = c.hard; if toggle(ui, &mut h, tr("Hard pixels, for pixel art")).changed() { ed.edit(tr("Hard pixels"), c.id, None, |c| c.hard = h); } }
    });
}

// ---- effects ----

fn effects(ui: &mut Ui, ed: &mut Editor, c: &Clip, sound: bool) {
    let list = if sound { &c.tone.fx } else { &c.fx };
    section(ui, if sound { "fx-sound" } else { "fx" }, if sound { tr("Sound effects") } else { tr("Effects") }, true, |ui| {
        let mut act: Option<(usize, u8)> = None;
        for (i, f) in list.iter().enumerate() {
            let Some(d) = (if sound { fx::sound_effect(&f.kind) } else { fx::effect(&f.kind) }) else { continue };
            let id = Eid::unique(("fx", f.id));
            let mut open: bool = ui.data(|d| d.get_temp(id)).unwrap_or(list.len() < 3 || i + 1 == list.len());
            let k = motion::enter(ui.ctx(), id.with("in"), 0.0, 0.25);
            let (r, resp) = ui.allocate_exact_size(vec2(W, 30.0), Sense::click());
            let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
            ui.painter().rect_filled(r, 8.0, RAISED.lerp_to_gamma(HOVER, h * 0.6).lerp_to_gamma(ADJUST, (1.0 - k) * 0.7));
            let on = ui.interact(Rect::from_center_size(pos2(r.left() + 15.0, r.center().y), Vec2::splat(24.0)), id.with("on"), Sense::click());
            (if f.on { EYE } else { EYE_OFF }).live(ui.painter(), &on, pos2(r.left() + 15.0, r.center().y), 14.0, false, if f.on { TEXT } else { FAINT });
            ui.painter().text(pos2(r.left() + 31.0, r.center().y), Align2::LEFT_CENTER, tr(d.name), bold(12.5), if f.on { TEXT } else { DIM });
            let del = ui.interact(Rect::from_center_size(pos2(r.right() - 15.0, r.center().y), Vec2::splat(24.0)), id.with("del"), Sense::click()).on_hover_text(tr("Remove"));
            X.live(ui.painter(), &del, pos2(r.right() - 15.0, r.center().y), 13.0, false, if del.hovered() { TEXT } else { DIM });
            if list.len() > 1 && resp.contains_pointer() { for (n, (ic, dx)) in [(DOWN, 37.0), (UP, 57.0)].into_iter().enumerate() { let b = ui.interact(Rect::from_center_size(pos2(r.right() - dx, r.center().y), Vec2::splat(20.0)), id.with(("m", n)), Sense::click()); ic.live(ui.painter(), &b, pos2(r.right() - dx, r.center().y), 13.0, false, if b.hovered() { TEXT } else { DIM }); if b.clicked() { act = Some((i, 3 + n as u8)); } } }
            if on.clicked() { act = Some((i, 1)); } else if del.clicked() { act = Some((i, 2)); } else if resp.clicked() { open = !open; ui.data_mut(|d| d.insert_temp(id, open)); }
            if open { ui.scope(|ui| { ui.set_opacity(k); params(ui, ed, c, f, d); }); ui.add_space(3.0); }
            if ed.focus_fx && i + 1 == list.len() { ed.focus_fx = false; let b = Rect::from_min_max(r.min, pos2(r.right(), ui.cursor().top())); ui.scroll_to_rect(b.expand(12.0), None); }
        }
        if let Some((i, a)) = act {
            ed.edit(tr("Effects"), c.id, None, |c| { let l = if sound { &mut c.tone.fx } else { &mut c.fx }; match a { 1 => l[i].on = !l[i].on, 2 => { l.remove(i); } 3 if i + 1 < l.len() => l.swap(i, i + 1), 4 if i > 0 => l.swap(i, i - 1), _ => {} } });
        }
        if list.is_empty() { note(ui, if sound { tr("Clean up a voice, or make it a robot.") } else { tr("Pick one from the shelf on the left.") }); }
        if list.iter().any(|f| f.kind != "shader") && button_w(ui, Some(STAR), tr("Keep these effects as my own"), false, Some(W)).clicked() { ed.keep_look(c); }
        if button_w(ui, Some(PLUS), tr("Add an effect"), false, Some(W)).clicked() { ed.tab = Some(Tab::Effects); ui.data_mut(|d| d.insert_temp(Eid::unique("fx-kind"), sound)); }
    });
}
fn params(ui: &mut Ui, ed: &mut Editor, c: &Clip, f: &Fx, d: &'static Def) {
    let l = (ed.t - c.at).clamp(0, c.long);
    if f.kind == "lut" {
        let n = if f.text.is_empty() { tr("Open a .cube file…").to_string() } else { Path::new(&f.text).file_stem().unwrap_or_default().to_string_lossy().into() };
        if button_w(ui, Some(FOLDER), &library::shorten(ui, &n, W - 60.0, 13.0), false, Some(W)).clicked() { ed.pick(Pick::Lut(c.id, f.id)); }
    }
    if f.kind == "shader" {
        let on = ed.code == Some((c.id, f.id));
        if button_w(ui, Some(CODE), tr("Write it"), on, Some(W)).clicked() { ed.code = if on { None } else { Some((c.id, f.id)) }; }
        for k in outtake_render::shader::knobs(&f.text) {
            use outtake_render::shader::Kind as K;
            let prop = |i: usize| Prop::Fx(f.id, (k.at + i) as u8);
            let v = |i: usize| f.p.get(k.at + i).map_or(k.def[i], |a| a.at(l));
            let show = |v: f32| if k.kind == K::Whole || k.max - k.min > 50.0 { format!("{v:.0}") } else { format!("{v:.2}") };
            match k.kind {
                K::Switch => { let mut on = v(0) > 0.5; if toggle(ui, &mut on, &k.name).changed() { set(ed, c, prop(0), on as u8 as f32, &k.name); } }
                K::Color => { let now = [v(0), v(1), v(2), if k.def.len() > 3 { v(3) } else { 1.0 }]; if let Some(n) = color(ui, (f.id, k.at), &k.name, now, k.def.len() > 3) { let (id, at, many) = (f.id, k.at, k.def.len()); ed.edit(&k.name, c.id, Some(key((f.id, k.at))), |c| if let Some(f) = c.fx.iter_mut().find(|f| f.id == id) { for i in 0..many { if let Some(a) = f.p.get_mut(at + i) { a.set(l, n[i]); } } }); } }
                _ => for i in 0..k.def.len() { let name = if k.def.len() > 1 { format!("{} {}", k.name, ["x", "y", "z", "w"][i]) } else { k.name.clone() }; row(ui, ed, c, prop(i), &spec(&name, k.min, k.max, &show, k.def[i])); }
            }
        }
        return;
    }
    for (n, x) in d.params.iter().enumerate() {
        let prop = Prop::Fx(f.id, n as u8);
        let v = f.p.get(n).map_or(x.def, |a| a.at(l));
        match x.kind {
            Kind::Part => row(ui, ed, c, prop, &Spec { per: 100.0, ..spec(tr(x.name), x.min, x.max, &pct, x.def) }),
            Kind::Num => { let show = |v: f32| if x.max - x.min > 50.0 { format!("{v:.0}") } else { format!("{:.1}", v).trim_end_matches(".0").to_string() }; row(ui, ed, c, prop, &spec(tr(x.name), x.min, x.max, &show, x.def)); }
            Kind::Angle => row(ui, ed, c, prop, &spec(tr(x.name), x.min, x.max, &deg, x.def)),
            Kind::Switch => { let mut on = v > 0.5; if toggle(ui, &mut on, tr(x.name)).changed() { set(ed, c, prop, on as u8 as f32, x.name); } }
            Kind::Pick(names) => { let all: Vec<&str> = names.split('|').collect(); let mut i = v.round() as usize; let l: Vec<(usize, &str)> = all.iter().enumerate().map(|(i, n)| (i, i18n::find(n))).collect(); if pick(ui, &mut i, &l, W) { set(ed, c, prop, i as f32, x.name); } }
            Kind::Color => { let g = |k: usize| f.p.get(n + k).map_or(0.0, |a| a.at(l)); let now = [g(0), g(1), g(2), 1.0]; if let Some(v) = color(ui, (f.id, n), tr(x.name), now, false) { let id = f.id; ed.edit(x.name, c.id, Some(key((f.id, n))), |c| if let Some(f) = c.fx.iter_mut().find(|f| f.id == id) { for k in 0..3 { if let Some(a) = f.p.get_mut(n + k) { a.set(l, v[k]); } } }); } }
            Kind::Point => {
                let y = Prop::Fx(f.id, n as u8 + 1);
                row(ui, ed, c, prop, &Spec { per: 100.0, ..spec(&format!("{}, {}", tr(x.name), tr("across")), 0.0, 1.0, &pct, 0.5) });
                row(ui, ed, c, y, &Spec { per: 100.0, ..spec(&format!("{}, {}", tr(x.name), tr("down")), 0.0, 1.0, &pct, 0.5) });
                if button_w(ui, Some(TARGET), tr("Follow something in the film"), false, Some(W)).clicked() { ed.aim_at(follow::Bind::Point(c.id, f.id, n as u8)); }
            }
            Kind::Rest => {}
        }
    }
}
fn masks(ui: &mut Ui, ed: &mut Editor, c: &Clip) {
    section(ui, "masks", tr("Masks"), false, |ui| {
        let mut gone = None;
        for m in &c.masks {
            let on = ed.mask == Some((c.id, m.id));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(match m.kind { MaskKind::Box => tr("Box"), MaskKind::Oval => tr("Circle"), MaskKind::Half => tr("Half"), MaskKind::Pen => tr("Drawn") }).font(bold(12.5)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if small(ui, X, false, tr("Remove")).clicked() { gone = Some(m.id) }
                    if small(ui, TARGET, ed.follow == Some(follow::Bind::Mask(c.id, m.id)), tr("Follow something in the film")).clicked() { ed.mask = Some((c.id, m.id)); ed.aim_at(follow::Bind::Mask(c.id, m.id)); }
                    if small(ui, PENCIL, on, tr("Shape it on the picture")).clicked() { ed.mask = if on { None } else { Some((c.id, m.id)) }; }
                });
            });
            let h = |v: f32| pct(v);
            let q = |n: u8| Prop::Mask(m.id, n);
            row(ui, ed, c, q(0), &Spec { per: 100.0, min: -10.0, max: 10.0, ..spec(tr("Across"), -1.0, 1.0, &h, 0.0) });
            row(ui, ed, c, q(1), &Spec { per: 100.0, min: -10.0, max: 10.0, ..spec(tr("Down"), -1.0, 1.0, &h, 0.0) });
            if m.kind != MaskKind::Half { row(ui, ed, c, q(2), &Spec { per: 100.0, max: 10.0, ..spec(tr("Width"), 0.0, 2.0, &h, 0.5) }); row(ui, ed, c, q(3), &Spec { per: 100.0, max: 10.0, ..spec(tr("Height"), 0.0, 2.0, &h, 0.5) }); }
            row(ui, ed, c, q(4), &spec(tr("Turn"), -180.0, 180.0, &deg, 0.0));
            row(ui, ed, c, q(5), &Spec { per: 100.0, ..spec(tr("Soft edge"), 0.0, 0.5, &h, 0.0) });
            let mut n = m.not;
            let id = m.id;
            if toggle(ui, &mut n, tr("Show what is outside")).changed() { ed.edit(tr("Mask"), c.id, None, |c| if let Some(m) = c.masks.iter_mut().find(|m| m.id == id) { m.not = n }); }
        }
        if let Some(id) = gone { ed.edit(tr("Remove mask"), c.id, None, |c| c.masks.retain(|m| m.id != id)); }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = (W - 12.0) / 4.0;
            for (k, n) in [(MaskKind::Box, "Box"), (MaskKind::Oval, "Circle"), (MaskKind::Half, "Half"), (MaskKind::Pen, "Draw")] {
                if !button_w(ui, None, tr(n), false, Some(w)).clicked() { continue; }
                let id = c.id;
                if ed.t < c.at || ed.t >= c.end() { ed.go(c.at); }
                if k == MaskKind::Pen { ed.mask = None; ed.follow = None; if ed.player.playing() { ed.player.stop(); } ed.pen = Some(follow::Pen { clip: id, line: vec![] }); continue; }
                ed.mask = ed.change(tr("Mask"), None, |p| { let n = p.id(); let c = p.clip_mut(id)?; c.masks.push(Mask { id: n, kind: k, x: 0.0.into(), y: 0.0.into(), w: 0.6.into(), h: 0.6.into(), turn: 0.0.into(), soft: 0.02.into(), round: 0.0.into(), not: false, points: vec![], rides: true }); Some((id, n)) });
            }
        });
    });
}

// ---- sound ----

fn sound(ui: &mut Ui, ed: &mut Editor, c: &Clip) {
    let decibel = |v: f32| if v <= -59.5 { tr("silent").to_string() } else { format!("{v:+.1} dB") };
    section(ui, "sound", tr("Sound"), true, |ui| {
        row(ui, ed, c, Prop::Gain, &Spec { min: -60.0, max: 24.0, ..spec(tr("Volume"), -40.0, 12.0, &decibel, 0.0) });
        let side = |v: f32| if v.abs() < 0.005 { tr("Middle").to_string() } else { format!("{:.0}% {}", v.abs() * 100.0, if v < 0.0 { tr("left") } else { tr("right") }) };
        row(ui, ed, c, Prop::Pan, &Spec { per: 100.0, ..spec(tr("Side"), -1.0, 1.0, &side, 0.0) });
        for (n, out) in [("Fade in", false), ("Fade out", true)] { let v = secs(if out { c.tone.fall } else { c.tone.rise }) as f32; if let Some(v) = plain(ui, (c.id, n), v, &Spec { max: secs(c.long) as f32, ..spec(tr(n), 0.0, 5.0, &time, 0.0) }) { ed.edit(tr(n), c.id, Some(key((c.id, n))), |c| if out { c.tone.fall = from_secs(v as f64) } else { c.tone.rise = from_secs(v as f64) }); } }
    });
    effects(ui, ed, c, true);
}

// ---- text and shapes ----

fn text(ui: &mut Ui, ed: &mut Editor, c: &Clip, x: &Arc<Text>) {
    fn put(ed: &mut Editor, c: &Clip, k: &str, f: impl Fn(&mut Text)) { let ids = ed.sel.clone(); let _ = c; ed.change(tr("Text"), Some(key((c.id, k))), |p| for i in ids { if let Some(c) = p.clip_mut(i) && let What::Text(t) = &mut c.what { f(Arc::make_mut(t)) } }); }
    section(ui, "text", tr("Text"), true, |ui| {
        let mut s = x.s.clone();
        let (lines, id) = (s.lines().count().clamp(2, 6), Eid::unique(("text-edit", c.id)));
        let r = egui::Frame::new().fill(RAISED).corner_radius(9).inner_margin(9).show(ui, |ui| ui.add(egui::TextEdit::multiline(&mut s).id(id).desired_width(W - 18.0).desired_rows(lines).frame(egui::Frame::NONE).font(font(14.0)))).inner;
        if r.changed() { let id = c.id; ed.edit(tr("Text"), id, Some(key((id, "words"))), |c| if let What::Text(t) = &mut c.what { let t = Arc::make_mut(t); if !t.words.is_empty() { respell(t, &s, c.long); } t.s = s; }); }
        if std::mem::take(&mut ed.focus_text) { r.request_focus(); let mut st = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default(); st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(x.s.chars().count())))); st.store(ui.ctx(), id); }
        let b = drop_row(ui, tr("Font"), &x.font);
        popup(&b, 300.0, |ui| fonts(ui, ed, c, x));
        let h = ed.p().h as f32;
        let show = |v: f32| px(v * h);
        if let Some(v) = plain(ui, (c.id, "size"), x.size, &Spec { per: h, min: 0.005, max: 2.0, ..spec(tr("Letter size"), 0.0, 0.4, &show, 0.1) }) { put(ed, c, "size", |t| t.size = v.max(0.005)); }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (a, i) in [(Align::Left, ALIGN_LEFT), (Align::Middle, ALIGN_CENTER), (Align::Right, ALIGN_RIGHT)] { if tool(ui, i, x.align == a, 28.0, "").clicked() { put(ed, c, "align", |t| t.align = a); } }
            ui.add_space(6.0);
            if tool(ui, TYPE, x.caps, 28.0, tr("Capitals")).clicked() { put(ed, c, "caps", |t| t.caps = !t.caps); }
        });
        if let Some(v) = color(ui, (c.id, "c1"), tr("Colour"), x.color, true) { put(ed, c, "c1", |t| t.color = v); }
        let mut two = x.color2.is_some();
        if toggle(ui, &mut two, tr("Second colour below")).changed() { put(ed, c, "two", |t| t.color2 = two.then_some([1.0, 0.42, 0.24, 1.0])); }
        if let Some(c2) = x.color2 && let Some(v) = color(ui, (c.id, "c2"), tr("Below"), c2, true) { put(ed, c, "c2", |t| t.color2 = Some(v)); }
        // Subtitles are many, and should look alike.
        if let Some(t) = ed.p().track_of(c.id).filter(|t| t.name == outtake_engine::speech::TRACK && t.clips.len() > 1).map(|t| t.id) && button_w(ui, Some(CAPTIONS), tr("Make every line look like this"), false, Some(W)).clicked() {
            let (look, place) = (x.clone(), c.place.clone());
            ed.change(tr("Subtitles"), None, |p| { if let Some(t) = p.track_mut(t) { for k in &mut t.clips { let k = Arc::make_mut(k); if let What::Text(t) = &mut k.what { let t = Arc::make_mut(t); *t = Text { s: std::mem::take(&mut t.s), words: std::mem::take(&mut t.words), ..(*look).clone() }; } k.place = place.clone(); } } });
        }
    });
    section(ui, "text-style", tr("Edge, shadow, background"), false, |ui| {
        if let Some(v) = plain(ui, (c.id, "edge"), x.edge, &Spec { per: 100.0, ..spec(tr("Edge"), 0.0, 0.3, &pct, 0.0) }) { put(ed, c, "edge", |t| { t.edge = v; if t.edge_color[3] == 0.0 { t.edge_color = [0.0, 0.0, 0.0, 1.0]; } }); }
        if x.edge > 0.0 && let Some(v) = color(ui, (c.id, "ec"), tr("Edge colour"), x.edge_color, true) { put(ed, c, "ec", |t| t.edge_color = v); }
        if let Some(v) = plain(ui, (c.id, "shadow"), x.shadow, &Spec { per: 100.0, ..spec(tr("Shadow"), 0.0, 0.3, &pct, 0.0) }) { put(ed, c, "shadow", |t| t.shadow = v); }
        if let Some(v) = plain(ui, (c.id, "sblur"), x.shadow_blur, &Spec { per: 100.0, ..spec(tr("Soft shadow or glow"), 0.0, 0.5, &pct, 0.0) }) { put(ed, c, "sblur", |t| t.shadow_blur = v); }
        if (x.shadow > 0.0 || x.shadow_blur > 0.0) && let Some(v) = color(ui, (c.id, "sc"), tr("Shadow colour"), x.shadow_color, true) { put(ed, c, "sc", |t| t.shadow_color = v); }
        let mut b = x.back.is_some();
        if toggle(ui, &mut b, tr("Background")).changed() { put(ed, c, "back", |t| t.back = b.then_some([0.05, 0.05, 0.06, 0.85])); }
        if let Some(bc) = x.back {
            if let Some(v) = color(ui, (c.id, "bc"), tr("Background colour"), bc, true) { put(ed, c, "bc", |t| t.back = Some(v)); }
            if let Some(v) = plain(ui, (c.id, "bpad"), x.back_pad, &Spec { per: 100.0, ..spec(tr("Room around it"), 0.0, 1.0, &pct, 0.3) }) { put(ed, c, "bpad", |t| t.back_pad = v); }
            if let Some(v) = plain(ui, (c.id, "bround"), x.back_round, &Spec { per: 100.0, ..spec(tr("Round corners"), 0.0, 1.0, &pct, 0.3) }) { put(ed, c, "bround", |t| t.back_round = v); }
        }
        if let Some(v) = plain(ui, (c.id, "gap"), x.gap, &Spec { per: 100.0, min: -0.3, max: 2.0, ..spec(tr("Between letters"), -0.1, 0.5, &pct, 0.0) }) { put(ed, c, "gap", |t| t.gap = v); }
        if let Some(v) = plain(ui, (c.id, "line"), x.line, &Spec { per: 100.0, ..spec(tr("Between lines"), 0.6, 2.0, &pct, 1.05) }) { put(ed, c, "line", |t| t.line = v); }
        if let Some(v) = plain(ui, (c.id, "width"), x.width, &Spec { per: 100.0, ..spec(tr("Longest line"), 0.1, 1.0, &pct, 0.86) }) { put(ed, c, "width", |t| t.width = v); }
    });
    section(ui, "text-move", tr("How the letters move"), true, |ui| {
        let all: Vec<Option<Move>> = MOVES.iter().copied().chain([Some(Move::Type)]).collect();
        for (out, name, now) in [(false, "In", x.enter), (true, "Out", x.leave)] {
            if let Some(m) = move_pick(ui, &format!("t{name}"), tr(name), now.map(|n| n.0), &all) { let (by, long) = now.map_or((By::Letter, (SEC / 2).min(c.long / 2)), |n| (n.1, n.2)); put(ed, c, name, |t| { let v = m.map(|m| (m, by, long)); if out { t.leave = v } else { t.enter = v } }); if m.is_some() { let t = if out { c.end() - long } else { c.at }; ed.go(t); ed.play(1.0); } }
            if let Some((m, by, d)) = now {
                let mut b = by;
                if pick(ui, &mut b, &[(By::Letter, tr("Letters")), (By::Word, tr("Words")), (By::Line, tr("Lines")), (By::All, tr("All"))], W) { put(ed, c, name, |t| { let v = Some((m, b, d)); if out { t.leave = v } else { t.enter = v } }); }
                if let Some(v) = plain(ui, (c.id, name, "d"), secs(d) as f32, &Spec { max: secs(c.long) as f32, ..spec(tr("For"), 0.05, 3.0, &time, 0.5) }) { put(ed, c, name, |t| { let v = Some((m, by, from_secs(v as f64))); if out { t.leave = v } else { t.enter = v } }); }
            }
        }
        let mut a = x.alive;
        note(ui, tr("While it stands"));
        if pick(ui, &mut a, &[(0, tr("Still")), (1, tr("Wave")), (2, tr("Wobble")), (3, tr("Rainbow")), (4, tr("Shiver"))], W) { put(ed, c, "alive", |t| t.alive = a); }
    });
}
/// New words take over the times of the old ones.
fn respell(t: &mut Text, s: &str, long: T) {
    let new: Vec<&str> = s.split_whitespace().collect();
    let old = std::mem::take(&mut t.words);
    if new.len() == old.len() { t.words = new.iter().zip(old).map(|(s, w)| Word { s: s.to_string(), ..w }).collect(); return; }
    let (a, z) = (old.first().map_or(0, |w| w.from), old.last().map_or(long, |w| w.to));
    let all: usize = new.iter().map(|w| w.chars().count() + 1).sum::<usize>().max(1);
    let mut at = 0;
    t.words = new.iter().map(|w| { let n = w.chars().count() + 1; let from = a + (z - a) * at as T / all as T; at += n; Word { s: w.to_string(), from, to: a + (z - a) * at as T / all as T } }).collect();
}
fn fonts(ui: &mut Ui, ed: &mut Editor, c: &Clip, x: &Arc<Text>) {
    let more = Eid::unique("fonts-more");
    let all: bool = ui.data(|d| d.get_temp(more)).unwrap_or(false);
    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
        ui.set_width(300.0);
        let put = |ed: &mut Editor, n: &str| { let ids = ed.sel.clone(); ed.change(tr("Font"), None, |p| for i in ids { if let Some(c) = p.clip_mut(i) && let What::Text(t) = &mut c.what { Arc::make_mut(t).font = n.into() } }); };
        let mut list: Vec<String> = outtake_render::text::FONTS.iter().map(|f| f.0.to_string()).collect();
        if all { list.extend(ed.comp.texts.families()); }
        for n in list {
            let (r, resp) = ui.allocate_exact_size(vec2(290.0, 46.0), Sense::click());
            if !ui.is_rect_visible(r) { continue; }
            let on = x.font == n;
            let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.1);
            // The name written in the font itself.
            let tex = ed.tiles.show(&ed.st, &mut ed.comp, ui.ctx(), &format!("font {n}"), None, 0.5, |p| { p.back = [42.0 / 255.0, 45.0 / 255.0, 48.0 / 255.0]; let id = p.id(); let c = Clip::new(id, What::Text(Arc::new(Text { s: format!("{n} Đẹp"), font: n.clone(), size: 0.17, width: 0.98, ..Default::default() })), 0, SEC); p.lay(c, None); });
            ui.painter().rect_filled(r, 8.0, RAISED);
            if let Some(t) = tex { let k = r.width() / tiles::TW as f32; let v = r.height() / (tiles::TH as f32 * k) * 0.5; ui.painter().add(egui::epaint::RectShape::filled(r, 8.0, Color32::WHITE).with_texture(t, Rect::from_min_max(pos2(0.0, 0.5 - v), pos2(1.0, 0.5 + v)))); }
            if on || h > 0.0 { ui.painter().rect_stroke(r, 8.0, Stroke::new(if on { 2.0 } else { 1.0 }, ON.gamma_multiply(if on { 1.0 } else { h * 0.7 })), StrokeKind::Inside); }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &n));
            if resp.clicked() { put(ed, &n); ui.close(); }
        }
        if !all && button_w(ui, None, tr("Fonts of this computer"), false, Some(290.0)).clicked() { ui.data_mut(|d| d.insert_temp(more, true)); }
    });
    let _ = c;
}
fn shape(ui: &mut Ui, ed: &mut Editor, c: &Clip, s: &outtake_core::Shape) {
    fn put(ed: &mut Editor, c: &Clip, k: &str, f: impl Fn(&mut outtake_core::Shape)) { let ids = ed.sel.clone(); ed.change(tr("Shape"), Some(key((c.id, k))), |p| for i in ids { if let Some(c) = p.clip_mut(i) && let What::Shape(s) = &mut c.what { f(s) } }); }
    section(ui, "shape", tr("Shape"), true, |ui| {
        let b = drop_row(ui, tr("Form"), tr(s.figure.name()));
        popup(&b, W - 20.0, |ui| { ui.spacing_mut().item_spacing.y = 1.0; for f in Figure::ALL { if item_on(ui, None, tr(f.name()), "", s.figure == f).clicked() { put(ed, c, "form", |s| s.figure = f); ui.close(); } } });
        let h = ed.p().h as f32;
        let show = |v: f32| px(v * h);
        row(ui, ed, c, Prop::ShapeW, &Spec { per: h, max: 6.0, ..spec(tr("Width"), 0.0, 1.8, &show, 0.3) });
        row(ui, ed, c, Prop::ShapeH, &Spec { per: h, max: 6.0, ..spec(tr("Height"), 0.0, 1.0, &show, 0.3) });
        if let Some(v) = color(ui, (c.id, "f"), tr("Colour"), s.fill, true) { put(ed, c, "f", |s| s.fill = v); }
        let mut two = s.fill2.is_some();
        if toggle(ui, &mut two, tr("Second colour below")).changed() { put(ed, c, "two", |s| s.fill2 = two.then_some([1.0, 0.42, 0.24, 1.0])); }
        if let Some(c2) = s.fill2 && let Some(v) = color(ui, (c.id, "f2"), tr("Below"), c2, true) { put(ed, c, "f2", |s| s.fill2 = Some(v)); }
        if let Some(v) = plain(ui, (c.id, "edge"), s.edge, &Spec { per: h, ..spec(tr("Edge"), 0.0, 0.08, &show, 0.0) }) { put(ed, c, "edge", |s| s.edge = v); }
        if s.edge > 0.0 && let Some(v) = color(ui, (c.id, "ec"), tr("Edge colour"), s.edge_color, true) { put(ed, c, "ec", |s| s.edge_color = v); }
        if matches!(s.figure, Figure::Box | Figure::Bubble) && let Some(v) = plain(ui, (c.id, "round"), s.round, &Spec { per: 100.0, ..spec(tr("Round corners"), 0.0, 1.0, &pct, 0.0) }) { put(ed, c, "round", |s| s.round = v); }
    });
}

// ---- colour ----

fn c32(c: [f32; 4]) -> Color32 { let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8; Color32::from_rgb(q(c[0]), q(c[1]), q(c[2])) }
fn hsv([r, g, b, _]: [f32; 4]) -> [f32; 3] { let (a, z) = (r.max(g).max(b), r.min(g).min(b)); let d = a - z; let h = if d < 1e-6 { 0.0 } else if a == r { ((g - b) / d).rem_euclid(6.0) } else if a == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } / 6.0; [h, if a > 0.0 { d / a } else { 0.0 }, a] }
fn rgb([h, s, v]: [f32; 3]) -> [f32; 3] { let f = |n: f32| { let k = (n + h * 6.0).rem_euclid(6.0); v - v * s * k.min(4.0 - k).clamp(0.0, 1.0) }; [f(5.0), f(3.0), f(1.0)] }
/// A colour with its name; pressing it opens the square to choose from.
pub fn color(ui: &mut Ui, id: impl std::hash::Hash, name: &str, now: [f32; 4], see: bool) -> Option<[f32; 4]> {
    let (r, resp) = ui.allocate_exact_size(vec2(W, 28.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(r, 8.0, RAISED.lerp_to_gamma(HOVER, h));
    ui.painter().text(pos2(r.left() + 9.0, r.center().y), Align2::LEFT_CENTER, name, font(12.0), DIM);
    let b = Rect::from_min_max(pos2(r.right() - 58.0, r.top() + 5.0), pos2(r.right() - 6.0, r.bottom() - 5.0));
    if now[3] < 0.995 { checks(ui.painter(), b.shrink(1.0), 5.0); }
    ui.painter().rect_filled(b, 5.0, c32(now).gamma_multiply(now[3]));
    ui.painter().rect_stroke(b, 5.0, Stroke::new(1.0, Color32::from_white_alpha(40)), StrokeKind::Inside);
    let id = Eid::unique(("color", key(id)));
    let mut out = None;
    popup(&resp, 236.0, |ui| {
        // The hue is remembered: grey has none of its own.
        let mut c = hsv(now);
        if c[1] < 0.004 || c[2] < 0.004 { if let Some(h) = ui.data(|d| d.get_temp::<[f32; 2]>(id)) { c[0] = h[0]; if c[2] < 0.004 { c[1] = h[1]; } } }
        let was = c;
        let (sq, a) = ui.allocate_exact_size(vec2(236.0, 150.0), Sense::click_and_drag());
        let mut m = egui::Mesh::default();
        const N: u32 = 12;
        for j in 0..=N { for i in 0..=N { let (s, v) = (i as f32 / N as f32, 1.0 - j as f32 / N as f32); let q = rgb([c[0], s, v]); m.colored_vertex(pos2(sq.left() + sq.width() * s, sq.top() + sq.height() * (1.0 - v)), c32([q[0], q[1], q[2], 1.0])); } }
        for j in 0..N { for i in 0..N { let a = j * (N + 1) + i; m.add_triangle(a, a + 1, a + N + 1); m.add_triangle(a + 1, a + N + 2, a + N + 1); } }
        ui.painter().add(m);
        if let Some(q) = a.interact_pointer_pos() { c[1] = ((q.x - sq.left()) / sq.width()).clamp(0.0, 1.0); c[2] = 1.0 - ((q.y - sq.top()) / sq.height()).clamp(0.0, 1.0); }
        let q = pos2(sq.left() + sq.width() * c[1], sq.top() + sq.height() * (1.0 - c[2]));
        ui.painter().circle_stroke(q, 7.0, Stroke::new(3.0, Color32::from_black_alpha(120)));
        ui.painter().circle_stroke(q, 7.0, Stroke::new(2.0, Color32::WHITE));
        let (bar, b) = ui.allocate_exact_size(vec2(236.0, 16.0), Sense::click_and_drag());
        let mut m = egui::Mesh::default();
        for i in 0..=24u32 { let u = i as f32 / 24.0; let q = rgb([u, 0.85, 1.0]); for y in [bar.top() + 3.0, bar.bottom() - 3.0] { m.colored_vertex(pos2(bar.left() + bar.width() * u, y), c32([q[0], q[1], q[2], 1.0])); } if i > 0 { let k = i * 2; m.add_triangle(k - 2, k - 1, k); m.add_triangle(k - 1, k, k + 1); } }
        ui.painter().add(m);
        if let Some(q) = b.interact_pointer_pos() { c[0] = ((q.x - bar.left()) / bar.width()).clamp(0.0, 0.9999); }
        ui.painter().circle(pos2(bar.left() + bar.width() * c[0], bar.center().y), 7.0, c32([rgb([c[0], 0.85, 1.0])[0], rgb([c[0], 0.85, 1.0])[1], rgb([c[0], 0.85, 1.0])[2], 1.0]), Stroke::new(2.0, Color32::WHITE));
        let mut al = now[3];
        if see { slide(ui, &mut al, Slide { name: tr("Solid"), min: 0.0, max: 1.0, curve: false, show: &percent }, 236.0); }
        let mut v = [now[0], now[1], now[2], al];
        if c != was { ui.data_mut(|d| d.insert_temp(id, [c[0], c[1]])); let q = rgb(c); v = [q[0], q[1], q[2], al]; }
        // Typed as on the web.
        let hex = id.with("hex");
        let say = c32(v);
        let say = format!("#{:02X}{:02X}{:02X}", say.r(), say.g(), say.b());
        let focus = ui.memory(|m| m.has_focus(hex));
        let mut s = if focus { ui.data(|d| d.get_temp(hex)).unwrap_or(say.clone()) } else { say };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(84.0, 26.0), Sense::hover());
            ui.painter().rect_filled(r, 7.0, RAISED);
            let e = ui.put(r.shrink2(vec2(8.0, 4.0)), egui::TextEdit::singleline(&mut s).id(hex).frame(egui::Frame::NONE).font(bold(12.0)).char_limit(7));
            if e.changed() { let d = s.trim_start_matches('#'); if d.len() == 6 && let Ok(n) = u32::from_str_radix(d, 16) { v = [(n >> 16 & 255) as f32 / 255.0, (n >> 8 & 255) as f32 / 255.0, (n & 255) as f32 / 255.0, al]; } }
            ui.data_mut(|d| d.insert_temp(hex, s));
            ui.spacing_mut().item_spacing.x = 4.0;
            for q in [[1.0, 1.0, 1.0], [0.06, 0.06, 0.07], [1.0, 0.84, 0.16], [1.0, 0.42, 0.24], [0.24, 0.72, 0.68], [0.55, 0.42, 0.95]] { let (r, b) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click()); ui.painter().rect_filled(r, 5.0, c32([q[0], q[1], q[2], 1.0])); if b.hovered() { ui.painter().rect_stroke(r, 5.0, Stroke::new(1.5, ON), StrokeKind::Inside); } if b.clicked() { v = [q[0], q[1], q[2], al]; } }
        });
        if v != now { out = Some(v); }
    });
    out
}

// ---- everything that isn't a clip ----

fn cut(ui: &mut Ui, ed: &mut Editor, id: Id) {
    let p = ed.p().clone();
    let Some(x) = p.clip(id).and_then(|c| c.cut.clone()) else { return };
    let Some(d) = fx::transition(&x.kind) else { return };
    header(ui, BLEND, ON, tr(d.name), tr("Transition"));
    section(ui, "cut", tr("Transition"), true, |ui| {
        let room = secs(p.cut_room(id)) as f32;
        if let Some(v) = plain(ui, (id, "long"), secs(x.long) as f32, &Spec { min: 0.05, max: room.max(0.06), ..spec(tr("Length"), 0.05, room.clamp(0.06, 3.0), &time, 0.5) }) { ed.edit(tr("Length of the transition"), id, Some(key((id, "cl"))), |c| if let Some(x) = &mut c.cut { x.long = from_secs(v as f64) }); }
        for (n, q) in d.params.iter().enumerate() {
            let v = x.p.get(n).copied().unwrap_or(q.def);
            let put = |ed: &mut Editor, v: Vec<(usize, f32)>| ed.edit(tr("Transition"), id, Some(key((id, n))), |c| if let Some(x) = &mut c.cut { while x.p.len() < d.params.len() { x.p.push(d.params[x.p.len()].def); } for (i, v) in v { x.p[i] = v; } });
            match q.kind {
                Kind::Pick(names) => { let l: Vec<(usize, &str)> = names.split('|').enumerate().map(|(i, n)| (i, i18n::find(n))).collect(); let mut i = v as usize; if pick(ui, &mut i, &l, W) { put(ed, vec![(n, i as f32)]); } }
                Kind::Color => { let g = |k: usize| x.p.get(n + k).copied().unwrap_or(d.params[n + k].def); if let Some(v) = color(ui, (id, n), tr(q.name), [g(0), g(1), g(2), 1.0], false) { put(ed, vec![(n, v[0]), (n + 1, v[1]), (n + 2, v[2])]); } }
                Kind::Rest => {}
                Kind::Angle => if let Some(v) = plain(ui, (id, n, 1), v, &spec(tr(q.name), q.min, q.max, &deg, q.def)) { put(ed, vec![(n, v)]); },
                Kind::Num => if let Some(v) = plain(ui, (id, n, 1), v, &spec(tr(q.name), q.min, q.max, &px, q.def)) { put(ed, vec![(n, v.round())]); },
                _ => if let Some(v) = plain(ui, (id, n, 1), v, &Spec { per: 100.0, ..spec(tr(q.name), q.min, q.max, &pct, q.def) }) { put(ed, vec![(n, v)]); },
            }
        }
    });
    if button_w(ui, Some(PLAY), tr("Watch it"), false, Some(W)).clicked() && let Some(c) = p.clip(id) { let t = (c.at - x.long / 2 - SEC / 3).max(0); ed.player.stop(); ed.go(t); ed.play(1.0); }
    if button_w(ui, Some(TRASH), tr("Remove"), false, Some(W)).clicked() { ed.delete(false); }
}
fn track(ui: &mut Ui, ed: &mut Editor, id: Id) {
    let p = ed.p().clone();
    let Some(t) = p.track(id).cloned() else { return };
    let sound = p.sounds.iter().any(|x| x.id == id);
    header(ui, if sound { MUSIC } else { FILM }, if sound { SOUNDS } else { FILMS }, if t.name.is_empty() { if sound { tr("Sound track") } else { tr("Picture track") } } else { &t.name }, &format!("{} {}", t.clips.len(), tr("clips")));
    section(ui, "track", tr("Track"), true, |ui| {
        let mut n = t.name.clone();
        let r = egui::Frame::new().fill(RAISED).corner_radius(8).inner_margin(egui::Margin::symmetric(9, 6)).show(ui, |ui| ui.add(egui::TextEdit::singleline(&mut n).desired_width(W - 18.0).frame(egui::Frame::NONE).font(font(13.0)).hint_text(egui::RichText::new(tr("Name")).color(FAINT)))).inner;
        if r.changed() { ed.change(tr("Rename"), Some(key(("track", id))), |p| if let Some(t) = p.track_mut(id) { t.name = n }); }
        if sound {
            if let Some(v) = plain(ui, (id, "g"), t.gain.v, &Spec { per: 100.0, max: 4.0, ..spec(tr("Volume"), 0.0, 2.0, &pct, 1.0) }) { ed.change(tr("Volume"), Some(key((id, "g"))), |p| if let Some(t) = p.track_mut(id) { t.gain = v.into() }); }
            let mut s = t.speech;
            if toggle(ui, &mut s, tr("Somebody speaks here")).changed() { ed.change(tr("Somebody speaks here"), None, |p| if let Some(t) = p.track_mut(id) { t.speech = s; if s { t.duck = 0.0; } }); }
            if !t.speech { if let Some(v) = plain(ui, (id, "d"), t.duck, &Spec { per: 100.0, ..spec(tr("Quieter while somebody speaks"), 0.0, 1.0, &pct, 0.0) }) { ed.change(tr("Quieter while somebody speaks"), Some(key((id, "d"))), |p| if let Some(t) = p.track_mut(id) { t.duck = v }); } }
            if t.duck > 0.0 && !p.sounds.iter().any(|t| t.speech) { note(ui, tr("Choose the track with the voice and switch on “Somebody speaks here”.")); }
        }
    });
}
fn mark(ui: &mut Ui, ed: &mut Editor, i: usize) {
    let p = ed.p().clone();
    let Some(m) = p.marks.get(i) else { return };
    header(ui, MARK, WORDS, if m.name.is_empty() { tr("Mark") } else { &m.name }, &clock(m.t, p.fps));
    ui.add_space(6.0);
    let mut n = m.name.clone();
    let r = egui::Frame::new().fill(RAISED).corner_radius(8).inner_margin(egui::Margin::symmetric(9, 6)).show(ui, |ui| ui.add(egui::TextEdit::singleline(&mut n).desired_width(W - 18.0).frame(egui::Frame::NONE).font(font(13.0)).hint_text(egui::RichText::new(tr("What happens here?")).color(FAINT)))).inner;
    if r.changed() { ed.change(tr("Mark"), Some(key(("mark", i))), |p| if let Some(m) = p.marks.get_mut(i) { m.name = n }); }
    if button_w(ui, Some(TRASH), tr("Remove"), false, Some(W)).clicked() { ed.delete(false); }
}
fn project(ui: &mut Ui, ed: &mut Editor) {
    let p = ed.p().clone();
    header(ui, CLAPPERBOARD, ON, &p.name, &format!("{}  ·  {} {}", short(p.end()), p.clips().count(), tr("clips")));
    section(ui, "project", tr("The film"), true, |ui| {
        if let Some(v) = color(ui, "back", tr("Behind everything"), [p.back[0], p.back[1], p.back[2], 1.0], false) { ed.change(tr("Behind everything"), Some(key("back")), |p| p.back = [v[0], v[1], v[2]]); }
    });
    section(ui, "hints", tr("Good to know"), true, |ui| {
        for (k, s) in [("Space", "Play and pause"), ("S", "Cut at the playhead"), ("Q  W", "Cut off what is before or after"), ("M", "Set a mark"), ("Ctrl+D", "Duplicate"), ("Tab", "Only the picture and the timeline"), ("F1", "All shortcuts")] {
            ui.horizontal(|ui| { let g = ui.painter().layout_no_wrap(k.into(), bold(11.5), TEXT); let (r, _) = ui.allocate_exact_size(vec2((g.size().x + 14.0).max(26.0), 22.0), Sense::hover()); ui.painter().rect_filled(r, 6.0, RAISED); ui.painter().galley(r.center() - g.size() * 0.5, g, TEXT); note(ui, tr(s)); });
        }
    });
}
