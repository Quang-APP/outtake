//! The shelf on the left: everything that can be put on the timeline.
use super::*;
use crate::ui::icons::*;
use egui::{Color32, Sense, Stroke, StrokeKind, Ui, Vec2};
use outtake_engine::strips::Spot as Place;
use outtake_sound::made;

pub const RAIL: f32 = 68.0;
#[derive(Clone, PartialEq, Debug)]
pub enum Thing { Media(Id), Text(usize), Shape(Figure), Adjust, Keys(Id), Effect(&'static str), /// One of one's own.
    Mine(u64), Cut(&'static str), Made(&'static str) }
/// Something on its way from the shelf to the timeline.
#[derive(Clone, Debug)]
pub struct Carry { pub thing: Thing, pub name: String, pub tex: Option<(egui::TextureId, Rect)>, pub icon: Icon, pub color: Color32 }

pub fn styles() -> &'static [(&'static str, fn() -> Text)] {
    fn t(s: &str, font: &str, size: f32) -> Text { Text { s: tr_text(s), font: font.into(), size, ..Default::default() } }
    fn tr_text(s: &str) -> String { i18n::find(s).into() }
    const W: [f32; 4] = [1.0; 4];
    const K: [f32; 4] = [0.05, 0.05, 0.06, 1.0];
    const Y: [f32; 4] = [1.0, 0.84, 0.16, 1.0];
    &[
        ("Plain", || t("Your text", "Archivo Black", 0.11)),
        ("Bold with an edge", || Text { edge: 0.09, edge_color: K, caps: true, enter: Some((Move::Pop, By::Word, SEC / 3)), ..t("Watch this", "Anton", 0.16) }),
        ("Boxed", || Text { color: K, back: Some(Y), back_round: 0.25, back_pad: 0.32, enter: Some((Move::Up, By::All, SEC / 3)), ..t("New update", "Montserrat", 0.09) }),
        ("Comic", || Text { color: Y, edge: 0.1, edge_color: K, shadow: 0.06, shadow_color: K, alive: 2, enter: Some((Move::Slam, By::Word, SEC / 3)), ..t("Boom!", "Bangers", 0.22) }),
        ("Soft and round", || Text { shadow: 0.05, shadow_color: [0.0, 0.0, 0.0, 0.45], shadow_blur: 0.12, enter: Some((Move::Pop, By::Letter, SEC / 2)), ..t("so cozy", "Baloo", 0.15) }),
        ("Typed", || Text { color: [0.62, 1.0, 0.62, 1.0], enter: Some((Move::Type, By::Letter, SEC)), align: Align::Left, ..t("> loading save…", "VT323", 0.13) }),
        ("Glow", || Text { color: [0.86, 0.98, 1.0, 1.0], shadow: 0.0, shadow_color: [0.1, 0.72, 1.0, 1.0], shadow_blur: 0.32, enter: Some((Move::Flicker, By::Letter, SEC / 2)), ..t("GAME ON", "Mona Wide", 0.12) }),
        ("Two colours", || Text { color: [1.0, 0.86, 0.42, 1.0], color2: Some([1.0, 0.42, 0.24, 1.0]), edge: 0.07, edge_color: K, enter: Some((Move::Drop, By::Letter, SEC / 2)), ..t("LEVEL UP", "Dela Gothic", 0.14) }),
        ("Block", || Text { color: W, edge: 0.06, edge_color: [0.24, 0.18, 0.5, 1.0], shadow: 0.08, shadow_color: [0.24, 0.18, 0.5, 1.0], alive: 1, ..t("BONUS", "Bungee", 0.16) }),
        ("Handwriting", || Text { enter: Some((Move::Fade, By::Letter, SEC / 2)), shadow: 0.02, shadow_color: [0.0, 0.0, 0.0, 0.5], shadow_blur: 0.08, ..t("a quiet evening", "Patrick Hand", 0.13) }),
        ("Film title", || Text { gap: 0.02, enter: Some((Move::Blur, By::Word, SEC * 2 / 3)), ..t("The Last Catch", "Playfair", 0.13) }),
        ("Sign", || Text { color: [1.0, 0.95, 0.86, 1.0], shadow: 0.05, shadow_color: [0.5, 0.12, 0.08, 0.9], enter: Some((Move::Swing, By::All, SEC / 2)), ..t("Fresh fish", "Lobster", 0.17) }),
        ("Lower title", || Text { back: Some([0.05, 0.05, 0.06, 0.82]), back_round: 0.18, back_pad: 0.34, align: Align::Left, size: 0.055, enter: Some((Move::Left, By::All, SEC / 3)), leave: Some((Move::Left, By::All, SEC / 4)), ..t("Dev log · week 12", "Archivo Narrow", 0.055) }),
        ("Rainbow", || Text { edge: 0.08, edge_color: K, alive: 3, enter: Some((Move::Grow, By::Letter, SEC / 2)), ..t("wow wow", "Baloo", 0.16) }),
    ]
}

fn go(ed: &mut Editor, t: Tab) { ed.tab = if ed.tab == Some(t) { None } else { Some(t) } }
pub fn show(ui: &mut Ui, ed: &mut Editor, open: f32, lib_width: f32) {
    let r = ui.max_rect();
    ui.painter().rect_filled(r, 0.0, PANEL);
    let rail = Rect::from_min_size(r.min, vec2(RAIL, r.height()));
    let mut u = ui.new_child(egui::UiBuilder::new().id_salt("rail").max_rect(rail.shrink2(vec2(6.0, 8.0))).layout(egui::Layout::top_down(egui::Align::Center)));
    u.set_clip_rect(rail.intersect(r));
    let high = ((rail.height() - 16.0 - 14.0) / 7.0).clamp(27.0, 50.0);
    egui::ScrollArea::vertical().id_salt("rail-scroll").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut u, |u| {
    u.spacing_mut().item_spacing.y = 2.0;
    for (t, i, n) in [(Tab::Media, FILM, "Media"), (Tab::Text, TYPE, "Text"), (Tab::Shapes, SHAPES, "Shapes"), (Tab::Effects, SPARKLES, "Effects"), (Tab::Cuts, BLEND, "Transitions"), (Tab::Sounds, MUSIC, "Sounds"), (Tab::Tools, WAND, "Tools")] {
        let on = ed.tab == Some(t);
        let (b, resp) = u.allocate_exact_size(vec2(RAIL - 12.0, high), Sense::click());
        let h = motion::ease(u.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
        let k = motion::ease(u.ctx(), resp.id.with("on"), on, 0.16);
        u.painter().rect_filled(b, 10.0, RAISED.gamma_multiply(h.max(k)));
        let c = DIM.lerp_to_gamma(TEXT, h.max(k));
        i.live(u.painter(), &resp, pos2(b.center().x, b.top() + high * if high < 34.0 { 0.31 } else { 0.36 }), if high < 34.0 { 14.0 } else if high < 43.0 { 16.0 } else { 20.0 }, on, c);
        u.painter().text(pos2(b.center().x, b.bottom() - if high < 34.0 { 6.5 } else if high < 43.0 { 8.0 } else { 11.0 }), Align2::CENTER_CENTER, tr(n), if on { bold(if high < 34.0 { 9.0 } else { 10.0 }) } else { font(if high < 34.0 { 9.0 } else { 10.0 }) }, c);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tr(n)));
        if resp.clicked() { go(ed, t); }
    }
    });
    ui.painter().vline(rail.right(), r.y_range(), Stroke::new(1.0, LINE));
    let last = Eid::unique("lib-tab");
    if let Some(t) = ed.tab { ui.data_mut(|d| d.insert_temp(last, t as u8)); }
    if open <= 0.01 { return; }
    let t = ed.tab.unwrap_or(match ui.data(|d| d.get_temp::<u8>(last)).unwrap_or(0) { 1 => Tab::Text, 2 => Tab::Shapes, 3 => Tab::Effects, 4 => Tab::Cuts, 5 => Tab::Sounds, 6 => Tab::Tools, _ => Tab::Media });
    let body = Rect::from_min_size(pos2(rail.right() + 1.0, r.top()), vec2(lib_width - 1.0, r.height()));
    let mut u = ui.new_child(egui::UiBuilder::new().id_salt(("shelf", t as u8)).max_rect(body));
    u.set_clip_rect(body.intersect(r));
    let k = motion::enter(ui.ctx(), Eid::unique(("shelf-in", t as u8)), 0.0, 0.2);
    u.set_opacity(k * open);
    u.painter().vline(body.right() - 0.5, r.y_range(), Stroke::new(1.0, LINE));
    let inner = body.shrink2(vec2(12.0, 0.0)).translate(vec2(-10.0 * (1.0 - k), 0.0));
    let mut u = u.new_child(egui::UiBuilder::new().id_salt("in").max_rect(inner));
    match t { Tab::Media => media(&mut u, ed), Tab::Text => text(&mut u, ed), Tab::Shapes => shapes(&mut u, ed), Tab::Effects => effects(&mut u, ed), Tab::Cuts => cuts(&mut u, ed), Tab::Sounds => sounds(&mut u, ed), Tab::Tools => super::tools::show(&mut u, ed) }
}
pub fn head(ui: &mut Ui, s: &str) { ui.add_space(12.0); ui.label(egui::RichText::new(s).font(bold(15.0))); }
fn search(ui: &mut Ui, id: &str) -> String {
    let id = Eid::unique(("search", id));
    let mut s: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    ui.painter().rect_filled(r, 8.0, RAISED);
    SEARCH.paint(ui.painter(), pos2(r.left() + 16.0, r.center().y), 15.0, false, DIM);
    ui.put(Rect::from_min_max(r.min + vec2(28.0, 5.0), r.max - vec2(8.0, 4.0)), egui::TextEdit::singleline(&mut s).frame(egui::Frame::NONE).font(font(13.0)).hint_text(egui::RichText::new(tr("Search")).color(FAINT)));
    ui.data_mut(|d| d.insert_temp(id, s.clone()));
    s.trim().to_lowercase()
}
/// Whether a word is what somebody typed, in either language, with or without the marks of Vietnamese.
fn fits(q: &str, name: &'static str) -> bool { if q.is_empty() { return true; } let q = plain(q); plain(name).contains(&q) || plain(tr(name)).contains(&q) }
pub fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ' | 'ẩ' | 'ẫ' | 'ậ' => 'a', 'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => 'e', 'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i', 'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ' | 'ở' | 'ỡ' | 'ợ' => 'o', 'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => 'u', 'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y', 'đ' => 'd', c => c }).collect()
}
fn columns(ui: &Ui) -> (usize, f32) { let w = ui.available_width() - 8.0; let n = ((w + 8.0) / 132.0).floor().max(2.0); (n as usize, (w - 8.0 * (n - 1.0)) / n) }
/// A picture with a name under it, that can be pressed and carried away.
pub struct Tile { pub resp: egui::Response, pub r: Rect }
pub fn tile(ui: &mut Ui, w: f32, name: &str, high: f32) -> Tile {
    let (all, resp) = ui.allocate_exact_size(vec2(w, high + 22.0), Sense::click_and_drag());
    let r = Rect::from_min_size(all.min, vec2(w, high));
    let h = motion::ease(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.14);
    ui.painter().rect_filled(r, 8.0, STAGE);
    let g = ui.painter().layout(name.into(), font(11.5), DIM.lerp_to_gamma(TEXT, h), f32::INFINITY);
    let p = ui.painter().with_clip_rect(Rect::from_min_size(pos2(all.left(), r.bottom()), vec2(w, 22.0)).intersect(ui.clip_rect()));
    if g.size().x > w - 4.0 { let s: String = shorten(ui, name, w - 6.0, 11.5); p.text(pos2(all.left() + 2.0, r.bottom() + 11.0), Align2::LEFT_CENTER, s, font(11.5), DIM.lerp_to_gamma(TEXT, h)); } else { p.galley(pos2(all.left() + 2.0, r.bottom() + 11.0 - g.size().y * 0.5), g, TEXT); }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    Tile { resp, r }
}
/// Cuts a name in the middle, since the end often tells takes apart.
pub fn shorten(ui: &Ui, s: &str, w: f32, size: f32) -> String {
    let wide = |s: &str| ui.painter().layout_no_wrap(s.into(), font(size), TEXT).size().x;
    if wide(s) <= w { return s.into(); }
    let c: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (2, c.len());
    while lo < hi { let n = (lo + hi).div_ceil(2); let t = middle(&c, n); if wide(&t) <= w { lo = n } else { hi = n - 1 } }
    middle(&c, lo)
}
fn middle(c: &[char], n: usize) -> String { if n >= c.len() { return c.iter().collect(); } let a = n * 3 / 5; c[..a].iter().chain(['…'].iter()).chain(c[c.len() - (n - a)..].iter()).collect() }
pub fn frame(ui: &Ui, t: &Tile, tex: Option<egui::TextureId>, uv: Option<Rect>) {
    let h = motion::ease(ui.ctx(), t.resp.id.with("h"), t.resp.hovered(), 0.14);
    if let Some(id) = tex { ui.painter().add(egui::epaint::RectShape::filled(t.r, 8.0, Color32::WHITE).with_texture(id, uv.unwrap_or(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))))); }
    if h > 0.0 { ui.painter().rect_stroke(t.r, 8.0, Stroke::new(1.5, ON.gamma_multiply(h)), StrokeKind::Inside); }
}
pub fn hover_time(ui: &Ui, r: &egui::Response) -> Option<f64> {
    let id = r.id.with("since");
    if !r.hovered() || motion::calm() { ui.data_mut(|d| d.remove::<f64>(id)); return None; }
    let now = ui.input(|i| i.time);
    let s = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
    Some(now - s)
}
pub fn start(ed: &mut Editor, r: &egui::Response, c: Carry) { if r.drag_started() { ed.carry = Some(c); } }
pub fn full() -> Rect { Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)) }

fn media(ui: &mut Ui, ed: &mut Editor) {
    let p = ed.p().clone();
    ui.add_space(7.0);
    ui.horizontal(|ui| { ui.set_height(30.0); ui.label(egui::RichText::new(tr("Media")).font(bold(15.0))); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.add_space(8.0); if button(ui, Some(PLUS), tr("Add files"), false).on_hover_text("Ctrl+I").clicked() { ed.pick(Pick::Media(Goal::Keep)); } }); });
    if p.media.is_empty() {
        ui.add_space(8.0);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, (ui.available_height() - 46.0).clamp(112.0, 190.0)), Sense::click());
        let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.14);
        ui.painter().rect_filled(r, 12.0, RAISED.gamma_multiply(0.35 + 0.4 * h));
        for s in egui::Shape::dashed_line(&[r.left_top() + vec2(12.0, 0.0), r.right_top() - vec2(12.0, 0.0)], Stroke::new(1.0, FAINT), 6.0, 5.0).into_iter().chain(egui::Shape::dashed_line(&[r.left_bottom() + vec2(12.0, 0.0), r.right_bottom() - vec2(12.0, 0.0)], Stroke::new(1.0, FAINT), 6.0, 5.0)).chain(egui::Shape::dashed_line(&[r.left_top() + vec2(0.0, 12.0), r.left_bottom() - vec2(0.0, 12.0)], Stroke::new(1.0, FAINT), 6.0, 5.0)).chain(egui::Shape::dashed_line(&[r.right_top() + vec2(0.0, 12.0), r.right_bottom() - vec2(0.0, 12.0)], Stroke::new(1.0, FAINT), 6.0, 5.0)) { ui.painter().add(s); }
        DOWNLOAD.live(ui.painter(), &resp, r.center() - vec2(0.0, 34.0), 26.0, false, DIM.lerp_to_gamma(TEXT, h));
        ui.painter().text(r.center() + vec2(0.0, 4.0), Align2::CENTER_CENTER, tr("Drop files here"), bold(14.0), TEXT);
        let mut j = egui::text::LayoutJob::simple(tr("Videos, pictures, sounds and SVG drawings").into(), font(12.0), DIM, r.width() - 50.0);
        j.halign = egui::Align::Center;
        let g = ui.painter().layout_job(j);
        ui.painter().galley(pos2(r.center().x, r.center().y + 20.0), g, DIM);
        if resp.clicked() { ed.pick(Pick::Media(Goal::Keep)); }
        ui.add_space(4.0);
        if button_w(ui, Some(RECORD), tr("Record something"), false, Some(ui.available_width() - 8.0)).clicked() { ed.record(); }
        return;
    }
    let q = if p.media.len() > 6 { ui.add_space(2.0); search(ui, "media") } else { String::new() };
    ui.add_space(4.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let (n, w) = columns(ui);
        let list: Vec<_> = p.media.iter().rev().filter(|m| !m.path.replace('\\', "/").contains("/holes/hole-")).filter(|m| q.is_empty() || plain(m.name()).contains(&plain(&q))).cloned().collect();
        for row in list.chunks(n) { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; for m in row { one(ui, ed, &p, m, w); } }); }
        if ed.busy > 0 { ui.add_space(6.0); note(ui, tr("Reading files…")); ui.ctx().request_repaint_after(Duration::from_millis(200)); }
        ui.add_space(12.0);
    });
}
fn one(ui: &mut Ui, ed: &mut Editor, p: &Arc<Project>, m: &Arc<Media>, w: f32) {
    let high = (w * 9.0 / 16.0).round();
    let t = tile(ui, w, m.name(), high);
    let gone = !Path::new(&m.path).exists();
    let color = match m.kind { MediaKind::Film => FILMS, MediaKind::Sound => SOUNDS, _ => STILL };
    let mut tex = None;
    if m.kind == MediaKind::Sound {
        ui.painter().rect_filled(t.r, 8.0, deep(SOUNDS));
        if let Some(l) = ed.strips.line(m.id, &m.path, m.sounds.first().map_or(0, |s| s.stream)) { wave(ui.painter(), t.r.shrink2(vec2(6.0, 10.0)), &l, 0.0, l.len() as f32, SOUNDS.lerp_to_gamma(Color32::WHITE, 0.25)); }
        frame(ui, &t, None, None);
    } else {
        // While the pointer moves over it, it shows that part of the film.
        let u = t.resp.hover_pos().filter(|_| m.kind == MediaKind::Film).map_or(0.12, |q| ((q.x - t.r.left()) / t.r.width()).clamp(0.0, 0.999));
        let at = if m.kind == MediaKind::Film { let l = us(m.long); let s = (l / 24).max(1); (l as f32 * u) as i64 / s * s } else { 0 };
        let place = Place { media: m.id, at };
        if !ed.tiles.strip.has(place) && !ed.strips.fails.contains(&m.id) { ed.strips.ask(place, &m.path, m.kind, m.turn); }
        if let Some((id, uv)) = ed.tiles.strip.get(place) {
            if m.alpha { checks(ui.painter(), t.r.shrink(1.0), 7.0); }
            let k = (t.r.width() / (uv.width() * 1920.0)).min(t.r.height() / (uv.height() * 1800.0));
            let s = vec2(uv.width() * 1920.0 * k, uv.height() * 1800.0 * k);
            let q = Rect::from_center_size(t.r.center(), s);
            ui.painter().add(egui::epaint::RectShape::filled(q, if s.x > t.r.width() - 2.0 && s.y > t.r.height() - 2.0 { 8.0 } else { 0.0 }, Color32::WHITE).with_texture(id, uv));
            tex = Some((id, uv));
        }
        frame(ui, &t, None, None);
        if let Some(q) = t.resp.hover_pos() && m.kind == MediaKind::Film { ui.painter().vline(q.x, t.r.y_range(), Stroke::new(1.0, ON)); }
    }
    let badge = |s: String, at: Pos2, a: Align2| { let g = ui.painter().layout_no_wrap(s, bold(10.5), Color32::WHITE); let r = a.anchor_size(at, g.size() + vec2(9.0, 4.0)); ui.painter().rect_filled(r, 5.0, Color32::from_black_alpha(165)); ui.painter().galley(r.center() - g.size() * 0.5, g, Color32::WHITE); };
    // The light copy: a ring while it is made, a feather's weight of a word when it is there.
    if let Some((id, j)) = &ed.light && *id == m.id {
        let c = t.r.left_bottom() + vec2(15.0, -15.0);
        ui.painter().circle_filled(c, 11.0, Color32::from_black_alpha(165));
        let k = j.share().clamp(0.02, 1.0);
        let v: Vec<Pos2> = (0..=(28.0 * k) as usize + 1).map(|i| { let a = (i as f32 / 28.0).min(k) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2; c + Vec2::angled(a) * 7.0 }).collect();
        ui.painter().circle_stroke(c, 7.0, Stroke::new(2.0, Color32::from_white_alpha(50)));
        ui.painter().add(egui::Shape::line(v, Stroke::new(2.0, ON)));
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }
    if !m.endless() { badge(short(m.long), t.r.max - vec2(5.0, 5.0), Align2::RIGHT_BOTTOM); }
    if gone { ui.painter().rect_filled(t.r, 8.0, Color32::from_black_alpha(170)); WARNING.paint(ui.painter(), t.r.center() - vec2(0.0, 8.0), 20.0, false, WARN); ui.painter().text(t.r.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, tr("Find it…"), bold(11.5), TEXT); }
    else if p.uses(m.id) > 0 { ui.painter().circle_filled(t.r.left_top() + vec2(11.0, 11.0), 4.0, color.lerp_to_gamma(Color32::WHITE, 0.2)); }
    // Adding needs no dragging.
    let plus = Rect::from_center_size(t.r.right_top() + vec2(-15.0, 15.0), Vec2::splat(22.0));
    if t.resp.contains_pointer() && !gone {
        let b = ui.interact(plus, t.resp.id.with("plus"), Sense::click()).on_hover_text(tr("Add at the playhead"));
        ui.painter().rect_filled(plus, 7.0, if b.hovered() { Color32::WHITE } else { ON });
        PLUS.live(ui.painter(), &b, plus.center(), 14.0, true, ON_TEXT);
        if b.clicked() { add(ed, m.id); }
    }
    if t.resp.clicked() && gone { ed.pick(Pick::Media(Goal::Mend(m.id))); }
    if t.resp.double_clicked() && !gone { add(ed, m.id); }
    start(ed, &t.resp, Carry { thing: Thing::Media(m.id), name: m.name().into(), tex, icon: if m.kind == MediaKind::Sound { MUSIC } else { FILM }, color });
    egui::Popup::context_menu(&t.resp).frame(card().inner_margin(6)).show(|ui| {
        ui.set_width(210.0);
        if item(ui, Some(PLUS), tr("Add at the playhead"), "").clicked() { add(ed, m.id); ui.close(); }
        if item(ui, Some(FOLDER), tr("Show the folder"), "").clicked() { desk::reveal(Path::new(&m.path)); ui.close(); }
        if outtake_engine::export::can_light(m) && !gone {
            if ed.light.as_ref().is_some_and(|l| l.0 == m.id) || ed.lights.contains(&m.id) { if item(ui, Some(X), tr("Stop the light copy"), "").clicked() { ed.lights.retain(|i| *i != m.id); if let Some((_, j)) = ed.light.as_ref().filter(|l| l.0 == m.id) { j.stop(); } ui.close(); } }
            else if ed.feed.light.contains_key(&m.id) { if item(ui, Some(GAUGE), tr("Preview from the original"), "").clicked() { ed.feed.light.remove(&m.id); if let Some(f) = outtake_engine::export::light_path(m) { let _ = std::fs::remove_file(f); } ui.close(); } }
            else if item(ui, Some(GAUGE), tr("Make a light copy"), "").clicked() { ed.lights.push(m.id); ui.close(); }
        }
        if item(ui, Some(SYNC), tr("Use another file…"), "").clicked() { ed.pick(Pick::Media(Goal::Mend(m.id))); ui.close(); }
        if item(ui, Some(TRASH), tr("Remove from the project"), "").clicked() { let id = m.id; ed.change(tr("Remove media"), None, |p| { let ids: Vec<Id> = p.clips().filter(|c| c.what.media() == Some(id)).map(|c| c.id).collect(); p.remove(&ids, false); p.media.retain(|x| x.id != id); }); ui.close(); }
    });
    t.resp.on_hover_ui(|ui| { ui.set_max_width(300.0); ui.label(egui::RichText::new(m.name()).font(bold(13.0))); let mut s = vec![]; if m.w > 0 { s.push(format!("{} × {}", m.w, m.h)); } if let Some(f) = m.fps { s.push(format!("{} fps", (f.f() * 100.0).round() / 100.0)); } if !m.codec.is_empty() { s.push(m.codec.to_uppercase()); } if m.sounds.len() > 1 { s.push(format!("{} {}", m.sounds.len(), tr("sounds"))); } note(ui, &s.join("  ·  ")); if m.kind != MediaKind::Sound && gone { note(ui, &m.path); } });
}
fn add(ed: &mut Editor, id: Id) {
    let first = ed.p().clips().next().is_none();
    let t = if first { 0 } else { ed.t };
    let v = ed.change(tr("Add files"), None, |p| {
        if first && let Some(m) = p.media(id).cloned() && m.kind == MediaKind::Film && (m.w > m.h) == (p.w > p.h) && m.w > 0 { let k = (2160.0 / m.w.min(m.h) as f32).min(1.0); (p.w, p.h) = (((m.w as f32 * k) as u32).max(16) & !1, ((m.h as f32 * k) as u32).max(16) & !1); if let Some(f) = m.fps { p.fps = Fps::near(f.f().clamp(23.0, 60.0)); } }
        lay_media(p, id, t, None)
    });
    ed.sel = v;
    ed.spot = Spot::None;
}
/// The outline of a sound: `a` to `z` are places in it, in hundredths of a second.
pub fn wave(p: &egui::Painter, r: Rect, l: &[u8], a: f32, z: f32, c: Color32) {
    let step = 2.0;
    let n = (r.width() / step) as usize;
    let mut m = egui::Mesh::default();
    let clip = p.clip_rect();
    for i in 0..n {
        let x = r.left() + i as f32 * step;
        if x < clip.left() - step || x > clip.right() { continue; }
        let (f, t) = (a + (z - a) * i as f32 / n as f32, a + (z - a) * (i + 1) as f32 / n as f32);
        let (f, t) = (f.min(t).max(0.0) as usize, f.max(t).ceil().max(0.0) as usize);
        let v = l.get(f.min(l.len())..t.max(f + 1).min(l.len())).and_then(|s| s.iter().max()).copied().unwrap_or(0) as f32 / 255.0;
        let h = (v * r.height()).max(1.0) * 0.5;
        m.add_colored_rect(Rect::from_min_max(pos2(x, r.center().y - h), pos2(x + step - 0.5, r.center().y + h)), c);
    }
    p.add(m);
}

fn text(ui: &mut Ui, ed: &mut Editor) {
    head(ui, tr("Text"));
    note(ui, tr("Click to add it at the playhead, or drag it."));
    ui.add_space(4.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let (n, w) = columns(ui);
        let all: Vec<usize> = (0..styles().len()).collect();
        for row in all.chunks(n) { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; for &i in row {
            let (name, make) = styles()[i];
            let t = tile(ui, w, tr(name), (w * 9.0 / 16.0).round());
            let hot = hover_time(ui, &t.resp).map(|s| s % 2.6);
            let tex = ed.tiles.show(&ed.st, &mut ed.comp, ui.ctx(), &format!("text {i} {}", ed.set.lang as u8), hot, 1.4, |p| {
                p.back = [0.165, 0.176, 0.188];
                let mut x = make();
                x.size = (x.size * 2.0).min(0.4);
                if i == 12 { x.size = 0.14; }
                let id = p.id();
                let mut c = Clip::new(id, What::Text(Arc::new(x)), 0, from_secs(2.6));
                // Everything has to fit into the tile.
                c.place.size = if name == "Film title" || name == "Handwriting" || name == "Typed" || name == "Bold with an edge" || name == "Boxed" { 0.72 } else { 0.85 }.into();
                p.lay(c, None);
            });
            frame(ui, &t, tex, None);
            if t.resp.clicked() { ed.add_text(make()); }
            start(ed, &t.resp, Carry { thing: Thing::Text(i), name: tr(name).into(), tex: tex.map(|t| (t, full())), icon: TYPE, color: WORDS });
        } }); }
        ui.add_space(12.0);
    });
}
fn shapes(ui: &mut Ui, ed: &mut Editor) {
    head(ui, tr("Shapes"));
    ui.add_space(4.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let w = ((ui.available_width() - 8.0 - 16.0) / 3.0).floor();
        for row in Figure::ALL.chunks(3) { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; for &f in row {
            let t = tile(ui, w, tr(f.name()), (w * 9.0 / 16.0).round());
            let tex = ed.tiles.show(&ed.st, &mut ed.comp, ui.ctx(), f.name(), None, 0.5, |p| { p.back = [0.165, 0.176, 0.188]; let id = p.id(); let mut c = Clip::new(id, What::Shape(outtake_core::Shape::new(f)), 0, SEC); c.place.size = if matches!(f, Figure::Box | Figure::Bubble | Figure::Arrow) { 1.8 } else { 2.3 }.into(); p.lay(c, None); });
            frame(ui, &t, tex, None);
            if t.resp.clicked() { place_thing(ed, &Thing::Shape(f), ed.t, None, None); }
            start(ed, &t.resp, Carry { thing: Thing::Shape(f), name: tr(f.name()).into(), tex: tex.map(|t| (t, full())), icon: SHAPES, color: FIGURE });
        } }); }
        ui.add_space(8.0);
        title(ui, tr("Layers"));
        let (n, w) = (2, (ui.available_width() - 16.0) / 2.0);
        let mut list = vec![(Thing::Adjust, "Adjustment", "Its effects change everything below it")];
        let takes: Vec<Id> = ed.p().media.iter().filter(|m| m.take.is_some()).map(|m| m.id).collect();
        if let Some(id) = takes.first() { list.push((Thing::Keys(*id), "Pressed keys", "Shows the keys that were pressed while recording")); }
        for row in list.chunks(n) { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; for (th, name, tip) in row {
            let t = tile(ui, w, tr(name), 46.0);
            ui.painter().rect_filled(t.r, 8.0, deep(ADJUST));
            LAYERS.live(ui.painter(), &t.resp, t.r.center(), 22.0, false, ADJUST.lerp_to_gamma(Color32::WHITE, 0.4));
            frame(ui, &t, None, None);
            if t.resp.clicked() { place_thing(ed, th, ed.t, None, None); }
            start(ed, &t.resp, Carry { thing: th.clone(), name: tr(name).into(), tex: None, icon: LAYERS, color: ADJUST });
            t.resp.on_hover_text(tr(tip));
        } }); }
    });
}
fn groups(all: &'static [fx::Def], q: &str) -> Vec<(&'static str, Vec<&'static fx::Def>)> {
    let mut v: Vec<(&'static str, Vec<&'static fx::Def>)> = vec![];
    for d in all { if !fits(q, d.name) && !fits(q, d.group) { continue; } match v.iter_mut().find(|g| g.0 == d.group) { Some(g) => g.1.push(d), None => v.push((d.group, vec![d])) } }
    v
}
fn effects(ui: &mut Ui, ed: &mut Editor) {
    head(ui, tr("Effects"));
    let id = Eid::unique("fx-kind");
    let mut sound: bool = ui.data(|d| d.get_temp(id)).unwrap_or(false);
    let w = ui.available_width() - 8.0;
    if pick(ui, &mut sound, &[(false, tr("Picture")), (true, tr("Sound"))], w) { ui.data_mut(|d| d.insert_temp(id, sound)); }
    let q = ui.scope(|ui| { ui.set_width(w); search(ui, "fx") }).inner;
    ui.add_space(2.0);
    egui::ScrollArea::vertical().id_salt(sound).auto_shrink([false, false]).show(ui, |ui| {
        if sound {
            if q.is_empty() { mine::show(ui, ed, true, 1, w); }
            for (g, l) in groups(fx::SOUND_EFFECTS, &q) {
                ui.add_space(4.0);
                title(ui, tr(g));
                for d in l {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 36.0), Sense::click_and_drag());
                    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
                    ui.painter().rect_filled(r, 8.0, RAISED.gamma_multiply(0.5 + 0.5 * h));
                    SOUND.live(ui.painter(), &resp, pos2(r.left() + 20.0, r.center().y), 17.0, false, SOUNDS.lerp_to_gamma(Color32::WHITE, 0.45));
                    ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, tr(d.name), font(13.0), TEXT);
                    if resp.clicked() { ed.add_effect(d.id); }
                    start(ed, &resp, Carry { thing: Thing::Effect(d.id), name: tr(d.name).into(), tex: None, icon: SOUND, color: SOUNDS });
                }
            }
            return;
        }
        let (n, w) = columns(ui);
        if q.is_empty() { mine::show(ui, ed, false, n, w); }
        let all = groups(fx::EFFECTS, &q);
        if all.is_empty() { note(ui, tr("Nothing by that name")); }
        for (g, l) in all {
            ui.add_space(6.0);
            title(ui, tr(g));
            for row in l.chunks(n) { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; for d in row {
                let t = tile(ui, w, tr(d.name), (w * 9.0 / 16.0).round());
                if !ui.is_rect_visible(t.r) { continue; }
                let hot = hover_time(ui, &t.resp);
                let tex = ed.tiles.show(&ed.st, &mut ed.comp, ui.ctx(), d.id, hot, 0.62, |p| show_effect(p, d));
                frame(ui, &t, tex, None);
                if t.resp.clicked() { ed.add_effect(d.id); }
                start(ed, &t.resp, Carry { thing: Thing::Effect(d.id), name: tr(d.name).into(), tex: tex.map(|t| (t, full())), icon: SPARKLES, color: ADJUST });
            } }); }
        }
        ui.add_space(12.0);
    });
}
fn show_effect(p: &mut Project, d: &'static fx::Def) {
    let cut = matches!(d.id, "outline" | "shadow" | "jelly" | "green" | "bulge");
    if cut { p.back = if d.id == "green" { [0.05, 0.72, 0.15] } else { [0.36, 0.55, 0.56] }; }
    let id = if cut { tiles::hero(p, 0, 3600 * SEC) } else { tiles::sea(p, 0, 3600 * SEC) };
    let n = p.id();
    let mut f = Fx::new(n, d.id);
    // Loud enough to be seen on something as small as a stamp.
    let mut set = |i: usize, v: f32| if let Some(a) = f.p.get_mut(i) { *a = v.into() };
    match d.id {
        "color" => { set(1, 0.35); set(2, 0.5); set(3, 0.25) } "blur" => set(0, 46.0), "motion" => set(0, 90.0), "tilt" => set(0, 50.0), "sharp" => set(0, 2.4), "glow" => { set(0, 1.3); set(2, 0.55) } "vignette" => set(0, 0.9), "shake" => set(0, 70.0), "sway" => set(0, 50.0), "wave" => { set(0, 34.0); set(1, 420.0) } "split" => set(0, 34.0), "grain" => { set(0, 0.7); set(1, 5.0) } "pixel" => set(0, 46.0), "crt" => { set(0, 0.35) } "halftone" => set(0, 30.0), "handheld" => set(0, 14.0), "ink" => set(1, 4.0), "outline" => set(0, 34.0), "shadow" => { set(0, 60.0); set(2, 30.0) } "censor" => { set(2, 0.24); set(3, 0.4); set(4, 60.0) } "flash" => { set(1, 1.0); set(0, 0.8) } "bulge" => set(2, 0.5), "pulse" => set(0, 0.3), "jelly" => set(0, 0.5), "manga" => set(0, 1.0), _ => {}
    }
    if let Some(c) = p.clip_mut(id) { if cut { c.place.size = 0.9.into(); } c.fx.push(f); }
}
fn cuts(ui: &mut Ui, ed: &mut Editor) {
    head(ui, tr("Transitions"));
    note(ui, tr("Drag one onto the place where two clips meet."));
    ui.add_space(4.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let (n, w) = columns(ui);
        for (g, l) in groups(fx::TRANSITIONS, "") {
            ui.add_space(4.0);
            title(ui, tr(g));
            for row in l.chunks(n) { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; for d in row {
                let t = tile(ui, w, tr(d.name), (w * 9.0 / 16.0).round());
                if !ui.is_rect_visible(t.r) { continue; }
                // Back and forth, with a moment to look at either side.
                let hot = hover_time(ui, &t.resp).map(|s| { let u = (s / 1.5) % 2.0; let u = if u > 1.0 { 2.0 - u } else { u }; 0.5 + ((u - 0.15) / 0.7).clamp(0.0, 0.999) });
                let tex = ed.tiles.show(&ed.st, &mut ed.comp, ui.ctx(), &format!("cut {}", d.id), hot, if d.id == "dip" { 0.72 } else { 0.98 }, |p| { let _ = tiles::sea(p, 0, SEC); let on = p.pictures[0].id; let id = tiles::camp(p, SEC, SEC); let _ = on; if let Some(c) = p.clip_mut(id) { c.cut = Some(Cut { kind: d.id.into(), long: SEC, p: vec![] }); } });
                frame(ui, &t, tex, None);
                if t.resp.clicked() { ed.add_cut(d.id, None); }
                start(ed, &t.resp, Carry { thing: Thing::Cut(d.id), name: tr(d.name).into(), tex: tex.map(|t| (t, full())), icon: BLEND, color: ON });
            } }); }
        }
        ui.add_space(12.0);
    });
}
/// Where the made sound lies as a file; written when it is first wanted.
pub fn made_file(id: &str) -> Option<PathBuf> {
    let d = store::data().join("sounds");
    let name = made::ALL.iter().find(|m| m.id == id)?.name;
    let f = d.join(format!("{name}.wav"));
    if !f.exists() { let _ = std::fs::create_dir_all(&d); made::write(&f, &made::make(id)?).ok()?; }
    Some(f)
}
fn sounds(ui: &mut Ui, ed: &mut Editor) {
    head(ui, tr("Sounds"));
    note(ui, tr("Click to hear it, drag it where it should be."));
    let q = ui.scope(|ui| { ui.set_width(ui.available_width() - 8.0); search(ui, "sounds") }).inner;
    ui.add_space(2.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let mut last = "";
        for m in made::ALL {
            if !fits(&q, m.name) && !fits(&q, m.group) { continue; }
            if m.group != last { last = m.group; ui.add_space(6.0); title(ui, tr(m.group)); }
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 36.0), Sense::click_and_drag());
            if !ui.is_rect_visible(r) { continue; }
            let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
            ui.painter().rect_filled(r, 8.0, RAISED.gamma_multiply(0.5 + 0.5 * h));
            let id = Eid::unique(("made", m.id));
            // Its outline, and how far it has been played.
            let l = ui.data(|d| d.get_temp::<Arc<Vec<u8>>>(id)).unwrap_or_else(|| { let v = made::make(m.id).unwrap_or_default(); let n = (v.len() / 90).max(2) & !1; let l = Arc::new(v.chunks(n).map(|c| (c.iter().fold(0f32, |a, x| a.max(x.abs())).powf(0.6) * 255.0) as u8).collect::<Vec<u8>>()); ui.data_mut(|d| d.insert_temp(id, l.clone())); l });
            let box_ = Rect::from_min_max(pos2(r.right() - 104.0, r.top() + 7.0), pos2(r.right() - 34.0, r.bottom() - 7.0));
            wave(ui.painter(), box_, &l, 0.0, l.len() as f32, SOUNDS.lerp_to_gamma(Color32::WHITE, 0.3).gamma_multiply(0.6 + 0.4 * h));
            PLAY.live(ui.painter(), &resp, pos2(r.left() + 18.0, r.center().y), 14.0, false, DIM.lerp_to_gamma(TEXT, h));
            ui.painter().text(pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, tr(m.name), font(13.0), TEXT);
            let plus = Rect::from_center_size(pos2(r.right() - 17.0, r.center().y), Vec2::splat(24.0));
            let b = ui.interact(plus, resp.id.with("plus"), Sense::click()).on_hover_text(tr("Add at the playhead"));
            ui.painter().rect_filled(plus, 7.0, HOVER.gamma_multiply(if b.hovered() { 1.0 } else { 0.0 }));
            PLUS.live(ui.painter(), &b, plus.center(), 15.0, false, DIM.lerp_to_gamma(TEXT, h));
            if b.clicked() { place_thing(ed, &Thing::Made(m.id), ed.t, None, None); }
            else if resp.clicked() { hear(ed, m.id); }
            start(ed, &resp, Carry { thing: Thing::Made(m.id), name: tr(m.name).into(), tex: None, icon: MUSIC, color: SOUNDS });
        }
        ui.add_space(12.0);
    });
}
/// Plays a sound once, beside whatever the timeline does.
fn hear(ed: &mut Editor, id: &str) {
    use std::sync::Mutex;
    static ON: Mutex<Option<outtake_sound::device::Running>> = Mutex::new(None);
    let Some(v) = made::make(id) else { return };
    let (mut at, vol) = (0, ed.set.volume.max(0.2));
    let r = outtake_sound::device::play(&ed.set.speaker, Box::new(move |b| { for x in b.iter_mut() { *x = v.get(at).copied().unwrap_or(0.0) * vol; at += 1; } }), Box::new(|_| {}));
    match r { Ok(r) => *ON.lock().unwrap() = Some(r), Err(e) => ed.fail(format!("{} {e}", tr("No sound:"))) }
}

/// Puts something from the shelf on the timeline. `over` is the clip it was dropped on.
pub fn place_thing(ed: &mut Editor, th: &Thing, t: T, on: Option<Id>, over: Option<Id>) {
    let t = ed.p().fps.snap(t.max(0));
    match th {
        Thing::Media(id) => { let id = *id; if let Some(o) = over { ed.change(tr("Add files"), None, |p| crate::plans::fill(p, o, id)); ed.sel = vec![o]; } else { let v = ed.change(tr("Add files"), None, |p| lay_media(p, id, t, on)); ed.sel = v; } }
        Thing::Text(i) => { let x = styles()[*i].1(); ed.lay(tr("Text"), |p| { let id = p.id(); Clip::new(id, What::Text(Arc::new(x)), t, 3 * SEC) }, on); }
        Thing::Shape(f) => { let f = *f; ed.lay(tr("Shape"), |p| { let id = p.id(); let mut c = Clip::new(id, What::Shape(outtake_core::Shape::new(f)), t, 3 * SEC); c.enter = Some((Move::Pop, SEC / 3)); c }, on); }
        Thing::Adjust => { ed.lay(tr("Adjustment"), |p| { let id = p.id(); Clip::new(id, What::Adjust, t, 4 * SEC) }, on); }
        Thing::Keys(m) => {
            let m = *m;
            // Exactly over the film it belongs to.
            let c = ed.p().clips().find(|c| matches!(c.what, What::Film { media } if media == m)).cloned();
            ed.lay(tr("Pressed keys"), |p| { let id = p.id(); let long = p.media(m).map_or(SEC, |m| m.long); let (at, long, from, speed) = c.map_or((t, long, 0, Anim::new(1.0)), |c| (c.at, c.long, c.from, c.speed.clone())); let mut c = Clip::new(id, What::Keys { media: m, style: 0 }, at, long); (c.from, c.speed) = (from, speed); c.place.y = 0.4.into(); c }, on);
        }
        Thing::Effect(k) => { if let Some(o) = over { if !ed.sel.contains(&o) { ed.choose(o, false); ed.sel = vec![o]; } } ed.add_effect(k); }
        Thing::Mine(k) => { if let Some(o) = over && !ed.sel.contains(&o) { ed.choose(o, false); ed.sel = vec![o]; } ed.add_mine(*k); }
        Thing::Cut(k) => ed.add_cut(k, over),
        Thing::Made(id) => {
            let Some(f) = made_file(id) else { ed.say(tr("The sound could not be written"), true); return };
            match import::look(&f) { Ok(m) => { let v = ed.change(tr("Sound"), None, |p| { let id = p.add_media(m); let on = on.or_else(|| p.sounds.iter().find(|k| k.clips.iter().all(|c| p.media(c.what.media().unwrap_or(0)).is_some_and(|m| m.path.contains("sounds")))).map(|k| k.id)); p.add_file(id, t, on, None) }); ed.sel = v; } Err(e) => ed.say(e, true) }
        }
    }
    ed.spot = if matches!(th, Thing::Cut(_)) { ed.spot.clone() } else { Spot::None };
}
/// What is being carried follows the pointer.
pub fn ghost(ctx: &egui::Context, ed: &mut Editor) {
    let Some(c) = ed.carry.clone() else { return };
    let (at, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.any_down()));
    let Some(at) = at else { return };
    if !down {
        ed.carry = None;
        let drop = ed.line.drop_on.take();
        if let Some((t, on, over)) = drop { place_thing(ed, &c.thing, t, on, over); }
        else if ed.look.area.is_some_and(|a| a.contains(at)) { let t = ed.t; let over = preview::hit(ed, at); place_thing(ed, &c.thing, t, None, over); }
        ctx.request_repaint();
        return;
    }
    let over = ed.line.drop_on.is_some();
    let k = motion::ease(ctx, Eid::unique("ghost"), !over || matches!(c.thing, Thing::Effect(_) | Thing::Mine(_) | Thing::Cut(_)), 0.12);
    let p = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Eid::unique("ghost")));
    let r = Rect::from_min_size(at + vec2(12.0, 10.0), if c.tex.is_some() { vec2(112.0, 63.0) } else { vec2(150.0, 34.0) });
    let k = 0.25 + 0.75 * k;
    p.add(shadow().as_shape(r, 8.0));
    p.rect_filled(r, 8.0, c.color.gamma_multiply(k));
    if let Some((id, uv)) = c.tex { p.add(egui::epaint::RectShape::filled(r.shrink(2.0), 6.0, Color32::WHITE.gamma_multiply(k)).with_texture(id, uv)); }
    else { c.icon.paint(&p, pos2(r.left() + 18.0, r.center().y), 16.0, true, ink(c.color)); let g = p.with_clip_rect(r.shrink(4.0)); g.text(pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, &c.name, bold(12.5), ink(c.color)); }
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    ctx.request_repaint();
}
