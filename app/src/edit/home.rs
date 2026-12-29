//! The first screen: what to start with, and what was open before.
use super::*;
use crate::ui::icons::*;
use egui::{Color32, Sense, Stroke, StrokeKind, Ui};

pub fn show(ui: &mut Ui, ed: &mut Editor) {
    let full = ui.max_rect();
    ui.painter().rect_filled(full, egui::CornerRadius { sw: 12, se: 12, nw: 0, ne: 0 }, STAGE);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let w = (full.width() - 96.0).clamp(300.0, 1040.0);
        let left = (full.width() - w) * 0.5;
        ui.add_space((full.height() * 0.085).clamp(18.0, 84.0));
        ui.horizontal(|ui| { ui.add_space(left); ui.vertical(|ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
            ui.label(egui::RichText::new(tr("What are we making today?")).font(bold(32.0)));
            ui.add_space(6.0);
            for i in 0..ed.lost.len().min(3) { if lost(ui, ed, i, w) { return; } }
            let one = ((w - 14.0 * 3.0) / 4.0).max(150.0);
            ui.horizontal(|ui| {
                if card_(ui, 0, one, tr("Wide video"), "16:9  ·  YouTube, Steam", |p, r, h| screen(p, r, vec2(16.0, 9.0), FILMS, h)) { ed.start(1920, 1080); }
                if card_(ui, 1, one, tr("Short video"), "9:16  ·  TikTok, Shorts", |p, r, h| screen(p, r, vec2(9.0, 16.0), FIGURE, h)) { ed.start(1080, 1920); }
                if card_(ui, 2, one, tr("Record"), tr("Your game or your screen"), |p, r, h| { let c = r.center(); p.circle_stroke(c, 25.0 + 4.0 * h, Stroke::new(2.0, REC.gamma_multiply(0.35 + 0.3 * h))); p.circle_filled(c, 15.0 + 2.0 * h, REC); }) { ed.record(); }
                if card_(ui, 3, one, tr("Open"), tr("A project from your disk"), |p, r, h| FOLDER.paint(p, r.center() - vec2(0.0, 3.0 * h), 36.0, false, WORDS)) { ed.pick(Pick::Open); }
            });
            if ed.recents.len() < 5 { example(ui, ed, w); }
            ui.add_space(8.0);
            title(ui, tr("Start from a finished shape"));
            ui.horizontal(|ui| for (i, x) in crate::plans::ALL.iter().enumerate() { if plan(ui, i, one, x) { ed.plan(i); } });
            if !ed.recents.is_empty() {
                ui.add_space(14.0);
                title(ui, tr("Recent"));
                recents(ui, ed, w);
            }
            ui.add_space(30.0);
        }); });
    });
}
/// A plan: its shape with the places in it, and what it is.
fn plan(ui: &mut Ui, n: usize, w: f32, x: &crate::plans::Plan) -> bool {
    let k = motion::enter(ui.ctx(), Eid::unique(("plan", n)), 0.24 + 0.04 * n as f32, 0.35);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 66.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.2);
    let r = r.translate(vec2(0.0, 12.0 * (1.0 - k) - 2.0 * h));
    let mut p = ui.painter().clone();
    p.set_opacity(k * p.opacity());
    p.rect_filled(r, 12.0, PANEL.lerp_to_gamma(RAISED, h));
    p.rect_stroke(r, 12.0, Stroke::new(1.0, LINE.lerp_to_gamma(HOVER, h)), StrokeKind::Inside);
    let s = Rect::from_center_size(pos2(r.left() + 37.0, r.center().y), if x.tall { vec2(24.0, 42.0) } else { vec2(48.0, 28.0) });
    p.rect_filled(s, 4.0, deep(TAPES[(n * 2 + 1) % 8]));
    for i in 0..3 { let u = ((h * 1.4 - i as f32 * 0.2).clamp(0.0, 1.0) * std::f32::consts::PI).sin(); p.circle_filled(s.center() + vec2((i as f32 - 1.0) * 7.0, -3.0 * u), 1.9, ON.gamma_multiply(0.8)); }
    let t = p.with_clip_rect(r.shrink(6.0).intersect(ui.clip_rect()));
    t.text(pos2(r.left() + 74.0, r.center().y - 9.0), Align2::LEFT_CENTER, library::shorten(ui, tr(x.name), w - 84.0, 13.5), bold(13.5), TEXT);
    t.text(pos2(r.left() + 74.0, r.center().y + 10.0), Align2::LEFT_CENTER, library::shorten(ui, tr(x.about), w - 84.0, 11.5), font(11.5), DIM);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(x.name)));
    resp.clicked()
}
fn screen(p: &egui::Painter, r: Rect, shape: egui::Vec2, c: Color32, h: f32) {
    let k = (r.width() * 0.62 / shape.x).min(r.height() * 0.74 / shape.y);
    let s = Rect::from_center_size(r.center(), shape * k);
    p.rect_filled(s.translate(vec2(0.0, 3.0)), 6.0, Color32::from_black_alpha(80));
    p.rect_filled(s, 6.0, deep(c));
    // Three strips of tape and a playhead that moves on when the pointer comes.
    let n = s.shrink(6.0);
    let y = |i: f32| n.bottom() - 6.0 - i * 9.0;
    for (i, (a, b, c)) in [(0.0, 0.7, SOUNDS), (0.0, 0.42, c), (0.46, 1.0, WORDS)].iter().enumerate() { let y = y(if i == 0 { 0.0 } else { 1.0 }); p.rect_filled(Rect::from_min_max(pos2(n.left() + n.width() * a, y - 3.0), pos2(n.left() + n.width() * b, y + 3.0)), 2.0, *c); }
    let x = n.left() + n.width() * (0.3 + 0.45 * motion::soft(h));
    p.vline(x, egui::Rangef::new(y(1.0) - 9.0, n.bottom()), Stroke::new(1.6, HEAD));
    let c = pos2(n.center().x, n.top() + (y(1.0) - n.top()) * 0.48);
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-5.0, -7.0), c + vec2(8.0, 0.0), c + vec2(-5.0, 7.0)], ON.gamma_multiply(0.75 + 0.25 * h), Stroke::NONE));
}
fn card_(ui: &mut Ui, n: usize, w: f32, name: &str, about: &str, art: impl FnOnce(&egui::Painter, Rect, f32)) -> bool {
    let k = motion::enter(ui.ctx(), Eid::unique(("start", n)), 0.05 * n as f32, 0.35);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 178.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.22);
    let r = r.translate(vec2(0.0, 16.0 * (1.0 - k) - 3.0 * h));
    let p = ui.painter().with_clip_rect(ui.clip_rect());
    let mut p = p;
    p.set_opacity(k * p.opacity());
    if h > 0.0 { p.add(egui::epaint::Shadow { offset: [0, 10], blur: 26, spread: 0, color: Color32::from_black_alpha((90.0 * h) as u8) }.as_shape(r, 14.0)); }
    p.rect_filled(r, 14.0, PANEL.lerp_to_gamma(RAISED, h));
    p.rect_stroke(r, 14.0, Stroke::new(1.0, LINE.lerp_to_gamma(HOVER, h)), StrokeKind::Inside);
    art(&p, Rect::from_min_size(r.min, vec2(w, 118.0)), h);
    p.text(pos2(r.left() + 16.0, r.bottom() - 42.0), Align2::LEFT_CENTER, name, bold(14.5), TEXT);
    p.with_clip_rect(r.shrink(8.0).intersect(ui.clip_rect())).text(pos2(r.left() + 16.0, r.bottom() - 21.0), Align2::LEFT_CENTER, library::shorten(ui, about, w - 30.0, 12.0), font(12.0), DIM);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp.on_hover_text(about).clicked()
}
/// The finished film to look into. Its picture moves while the pointer is on it.
fn example(ui: &mut Ui, ed: &mut Editor, w: f32) {
    let k = motion::enter(ui.ctx(), Eid::unique("example"), 0.22, 0.4);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 132.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.22);
    let since = Eid::unique("example-since");
    let now = ui.input(|i| i.time);
    let from: f64 = if resp.hovered() { ui.data_mut(|d| *d.get_temp_mut_or_insert_with(since, || now)) } else { ui.data_mut(|d| d.remove::<f64>(since)); now };
    let tex = ed.tiles.wide(&ed.st, &mut ed.comp, ui.ctx(), "example", resp.hovered().then(|| (now - from) % 4.0), 2.2, |p| {
        let i = tiles::sea(p, 0, 4 * SEC);
        if let Some(c) = p.clip_mut(i) { c.place.size = Anim { v: 1.0, keys: vec![outtake_core::Key { t: 0, v: 2.3, ease: Ease::Soft }, outtake_core::Key { t: 4 * SEC, v: 2.55, ease: Ease::Soft }] }; c.place.y = 0.1.into(); }
        let i = tiles::hero(p, SEC / 5, 4 * SEC - SEC / 5);
        if let Some(c) = p.clip_mut(i) { c.place.size = 0.8.into(); c.place.x = 1.25.into(); c.place.y = 0.12.into(); c.enter = Some((Move::Up, SEC / 2)); }
        let id = p.id();
        let mut c = Clip::new(id, What::Text(Arc::new(Text { s: "The Last Catch".into(), font: "Playfair".into(), size: 0.24, gap: 0.02, shadow_blur: 0.18, shadow_color: [0.02, 0.1, 0.16, 0.8], enter: Some((Move::Blur, By::Letter, SEC)), ..Default::default() })), SEC / 4, 4 * SEC - SEC / 4);
        c.place.x = (-0.1).into();
        p.lay(c, None);
    });
    let mut p = ui.painter().clone();
    p.set_opacity(k * p.opacity());
    let r = r.translate(vec2(0.0, 16.0 * (1.0 - k)));
    p.rect_filled(r, 14.0, PANEL.lerp_to_gamma(RAISED, h));
    let native_w = r.height() * tiles::WW as f32 / tiles::WH as f32;
    let image_w = native_w.min((r.width() - 300.0).max(r.width() * 0.40));
    let f = Rect::from_min_max(pos2(r.right() - image_w, r.top()), r.max);
    if let Some(t) = tex {
        let span = (image_w / native_w).min(1.0);
        let uv = Rect::from_min_max(pos2((1.0 - span) * 0.5, 0.0), pos2((1.0 + span) * 0.5, 1.0));
        p.add(egui::epaint::RectShape::filled(f, egui::CornerRadius { nw: 0, sw: 0, ne: 14, se: 14 }, Color32::WHITE).with_texture(t, uv));
    }
    p.rect_stroke(r, 14.0, Stroke::new(1.0, LINE.lerp_to_gamma(HOVER, h)), StrokeKind::Inside);
    let c = pos2(r.left() + 44.0, r.center().y);
    p.circle_filled(c, 21.0 + 1.5 * h, ON);
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-6.0, -9.0), c + vec2(10.0, 0.0), c + vec2(-6.0, 9.0)], ON_TEXT, Stroke::NONE));
    let text_w = (f.left() - r.left() - 104.0).max(48.0);
    let title = ui.painter().layout(tr("Open the example").into(), bold(16.0), TEXT, text_w);
    let desc = ui.painter().layout(tr("A short trailer with keys, effects and sounds to take apart.").into(), font(12.5), DIM, text_w);
    let y = (r.center().y - (title.size().y + 5.0 + desc.size().y) * 0.5).max(r.top() + 8.0);
    let text_painter = p.with_clip_rect(Rect::from_min_max(r.min + vec2(80.0, 5.0), pos2(f.left() - 8.0, r.bottom() - 5.0)).intersect(ui.clip_rect()));
    text_painter.galley(pos2(r.left() + 84.0, y), title.clone(), TEXT);
    text_painter.galley(pos2(r.left() + 84.0, y + title.size().y + 5.0), desc, DIM);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Open the example")));
    if resp.clicked() { ed.sample(); }
}
/// Something was left behind by a crash: that comes first.
fn lost(ui: &mut Ui, ed: &mut Editor, i: usize, w: f32) -> bool {
    let (b, _) = ui.allocate_exact_size(vec2(w, 58.0), Sense::hover());
    ui.painter().rect_filled(b, 13.0, RAISED);
    ui.painter().rect_filled(Rect::from_min_size(b.min + vec2(0.0, 12.0), vec2(3.0, 34.0)), 2.0, WARN);
    RECENT.paint(ui.painter(), pos2(b.left() + 28.0, b.center().y), 20.0, false, WARN);
    let s = &ed.lost[i];
    ui.painter().text(pos2(b.left() + 52.0, b.center().y - 9.0), Align2::LEFT_CENTER, format!("“{}”", s.project.name), bold(13.5), TEXT);
    ui.painter().text(pos2(b.left() + 52.0, b.center().y + 10.0), Align2::LEFT_CENTER, format!("{}  ·  {}", tr("Not saved when it closed"), ago(s.when)), font(12.0), DIM);
    let mut u = ui.new_child(egui::UiBuilder::new().id_salt(("lost", i)).max_rect(b.shrink2(vec2(12.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    if button(&mut u, None, tr("Bring it back"), true).clicked() { ed.recover(i); return true; }
    if button(&mut u, None, tr("Let it go"), false).clicked() { let s = ed.lost.remove(i); let _ = std::fs::remove_file(s.file); return true; }
    false
}
pub fn ago(when: u64) -> String {
    let s = store::now().saturating_sub(when);
    let vi = i18n::now() == i18n::Lang::Vi;
    let f = |n: u64, en: &str, vn: &str| if vi { format!("{n} {vn} trước") } else { format!("{n} {en}{} ago", if n == 1 { "" } else { "s" }) };
    if s < 90 { tr("just now").into() } else if s < 5400 { f(s / 60, "minute", "phút") } else if s < 129_600 { f(s.div_ceil(3600), "hour", "giờ") } else { f(s / 86_400, "day", "ngày") }
}
fn recents(ui: &mut Ui, ed: &mut Editor, w: f32) {
    let n = ((w + 14.0) / 236.0).floor().max(2.0) as usize;
    let one = (w - 14.0 * (n - 1) as f32) / n as f32;
    let list = ed.recents.clone();
    let mut act: Option<Box<dyn FnOnce(&mut Editor)>> = None;
    for (row, l) in list.chunks(n).enumerate() {
        ui.horizontal(|ui| for (i, x) in l.iter().enumerate() {
            let k = motion::enter(ui.ctx(), Eid::unique(("recent", row * n + i)), 0.18 + 0.04 * (row * n + i).min(8) as f32, 0.3);
            let high = (one * 9.0 / 16.0).round();
            let (r, resp) = ui.allocate_exact_size(vec2(one, high + 46.0), Sense::click());
            let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.2);
            let mut p = ui.painter().clone();
            p.set_opacity(k * p.opacity());
            let r = r.translate(vec2(0.0, 12.0 * (1.0 - k)));
            let f = Rect::from_min_size(r.min, vec2(one, high));
            p.rect_filled(f, 11.0, PANEL);
            if let Some(t) = ed.tiles.face(ui.ctx(), &store::face(&x.path)) {
                let s = t.size_vec2();
                if s.x >= s.y { let uv = { let a = s.x / s.y; let b = f.width() / f.height(); if a > b { let m = b / a; Rect::from_min_max(pos2(0.5 - m * 0.5, 0.0), pos2(0.5 + m * 0.5, 1.0)) } else { let m = a / b; Rect::from_min_max(pos2(0.0, 0.5 - m * 0.5), pos2(1.0, 0.5 + m * 0.5)) } }; p.add(egui::epaint::RectShape::filled(f, 11.0, Color32::WHITE).with_texture(t.id(), uv)); }
                else { let q = Rect::from_center_size(f.center(), s * (f.height() / s.y)); p.image(t.id(), q, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
            } else { FILM.paint(&p, f.center(), 26.0, false, FAINT); }
            p.rect_stroke(f, 11.0, Stroke::new(1.0 + h, LINE.lerp_to_gamma(ON, h)), StrokeKind::Inside);
            if x.long > 0 { let g = p.layout_no_wrap(short(x.long), bold(11.0), Color32::WHITE); let b = Rect::from_min_size(f.max - g.size() - vec2(15.0, 10.0), g.size() + vec2(9.0, 4.0)); p.rect_filled(b, 5.0, Color32::from_black_alpha(165)); p.galley(b.min + vec2(4.5, 2.0), g, Color32::WHITE); }
            let name = library::shorten(ui, &x.name, one - 6.0, 13.0);
            p.text(pos2(r.left() + 2.0, f.bottom() + 14.0), Align2::LEFT_CENTER, name, bold(13.0), TEXT);
            p.text(pos2(r.left() + 2.0, f.bottom() + 32.0), Align2::LEFT_CENTER, ago(x.when), font(12.0), DIM);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &x.name));
            let path = x.path.clone();
            if resp.clicked() { let p = path.clone(); act = Some(Box::new(move |ed| { ed.load(&p); })); }
            egui::Popup::context_menu(&resp).frame(card().inner_margin(6)).show(|ui| { ui.set_width(210.0); if item(ui, Some(FOLDER), tr("Show the folder"), "").clicked() { desk::reveal(&path); ui.close(); } if item(ui, Some(X), tr("Remove from this list"), "").clicked() { let p = path.clone(); act = Some(Box::new(move |ed| { store::forget(&p); ed.recents = store::recents(); })); ui.close(); } });
        });
    }
    if let Some(f) = act { f(ed); }
}
