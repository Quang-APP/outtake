//! The bar along the top: the project, undo, its shape, recording and exporting.
use super::*;
use crate::ui::icons::*;
use egui::{Color32, Sense, Stroke, Ui};

pub const HIGH: f32 = 46.0;
pub fn show(ui: &mut Ui, ed: &mut Editor, win: &mut Win) {
    let r = ui.max_rect();
    ui.painter().rect_filled(r, egui::CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, PANEL);
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, LINE));
    let back = ui.interact(r, Eid::unique("titlebar"), Sense::click_and_drag());
    if back.double_clicked() { win.max = true; } else if back.drag_started() { win.drag = true; }
    let mut l = ui.new_child(egui::UiBuilder::new().id_salt("left").max_rect(r.shrink2(vec2(10.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    l.spacing_mut().item_spacing.x = 4.0;
    menu(&mut l, ed);
    if ed.open.is_some() {
        l.add_space(2.0);
        name(&mut l, ed);
        let (u, re) = { let o = ed.open.as_ref().unwrap(); (o.undo.last().map(|s| s.name.clone()), o.redo.last().map(|s| s.name.clone())) };
        let tip = |a: &str, k: &str, l: &Option<String>| l.as_ref().map_or(a.to_string(), |l| format!("{a}: {l}\n{k}"));
        if l.add_enabled_ui(u.is_some(), |ui| tool(ui, UNDO, false, 32.0, &tip(tr("Undo"), "Ctrl+Z", &u))).inner.clicked() { ed.undo(); }
        if l.add_enabled_ui(re.is_some(), |ui| tool(ui, REDO, false, 32.0, &tip(tr("Redo"), "Ctrl+Shift+Z", &re))).inner.clicked() { ed.redo(); }
    }
    let used = l.min_rect().right();
    let mut q = ui.new_child(egui::UiBuilder::new().id_salt("right").max_rect(r.shrink2(vec2(6.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    q.spacing_mut().item_spacing.x = 2.0;
    if window_button(&mut q, X, tr("Close"), true).clicked() { win.close = true; }
    if window_button(&mut q, MAXIMIZE, if win.maximized { tr("Smaller") } else { tr("Larger") }, false).clicked() { win.max = true; }
    if window_button(&mut q, MINUS, tr("Hide"), false).clicked() { win.min = true; }
    q.add_space(8.0);
    if ed.open.is_some() {
        if button(&mut q, Some(EXPORT), tr("Export"), true).on_hover_text("Ctrl+E").clicked() { ed.ask_export(); }
        q.add_space(6.0);
        record(&mut q, ed);
        jobs(&mut q, ed);
        let label = tr("Connect to AI");
        let need = q.painter().layout_no_wrap(label.into(), bold(13.0), TEXT).size().x + 48.0;
        if q.min_rect().left() - used > need + 12.0 && r.width() >= 1130.0 {
            if button(&mut q, Some(WAND), label, false).clicked() { ed.connect_ai(); }
        } else if q.min_rect().left() - used > 42.0 {
            if tool(&mut q, WAND, false, 32.0, label).clicked() { ed.connect_ai(); }
        }
        let end = q.min_rect().left();
        let w = 190.0;
        if used + w + 20.0 < end { let c = r.center().x.clamp(used + w * 0.5 + 6.0, end - w * 0.5 - 6.0); let mut m = ui.new_child(egui::UiBuilder::new().id_salt("mid").max_rect(Rect::from_center_size(pos2(c, r.center().y), vec2(w, HIGH))).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight))); shape(&mut m, ed); }
    } else { if tool(&mut q, SETTINGS, false, 32.0, tr("Settings")).clicked() { ed.dialog = Some(Dialog::Settings); } if button(&mut q, Some(WAND), tr("Connect to AI"), false).clicked() { ed.connect_ai(); } jobs(&mut q, ed); }
}
pub fn window_button(ui: &mut Ui, icon: Icon, tip: &str, close: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 30.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(r, 8.0, if close { Color32::from_rgb(214, 64, 52) } else { HOVER }.gamma_multiply(h));
    icon.paint(ui.painter(), r.center(), if icon == MAXIMIZE { 13.0 } else { 16.0 }, false, if close && h > 0.5 { Color32::WHITE } else { DIM.lerp_to_gamma(TEXT, h) });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    resp
}
fn name(ui: &mut Ui, ed: &mut Editor) {
    let id = Eid::unique("project-name");
    let typing: Option<String> = ui.data(|d| d.get_temp(id));
    let now = ed.p().name.clone();
    if let Some(mut s) = typing {
        let (r, _) = ui.allocate_exact_size(vec2(200.0, 28.0), Sense::hover());
        ui.painter().rect_filled(r, 8.0, RAISED);
        let e = ui.put(r.shrink2(vec2(8.0, 4.0)), egui::TextEdit::singleline(&mut s).frame(egui::Frame::NONE).font(bold(13.0)));
        if !e.has_focus() && !e.lost_focus() { e.request_focus(); }
        if e.lost_focus() { let s = s.trim().to_string(); if !s.is_empty() && s != now { ed.change(tr("Rename"), None, |p| p.name = s); } ui.data_mut(|d| d.remove::<String>(id)); } else { ui.data_mut(|d| d.insert_temp(id, s)); }
        return;
    }
    let s = library::shorten(ui, &now, 200.0, 13.0);
    let g = ui.painter().layout_no_wrap(s, bold(13.0), TEXT);
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(14.0, 10.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(r, 7.0, RAISED.gamma_multiply(h));
    ui.painter().galley(r.center() - g.size() * 0.5, g, TEXT);
    if resp.on_hover_text(tr("Click to rename")).clicked() { ui.data_mut(|d| d.insert_temp(id, now)); }
    // Not saved yet: a dot, no words.
    let k = motion::ease(ui.ctx(), Eid::unique("dirty"), ed.dirty(), 0.2);
    let (d, dr) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
    ui.painter().circle_filled(d.center(), 3.0 * k, DIM);
    if ed.dirty() { dr.on_hover_text(tr("Not saved yet")); }
}
fn record(ui: &mut Ui, ed: &mut Editor) {
    let g = ui.painter().layout_no_wrap(tr("Record").into(), bold(13.0), TEXT);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 42.0, 32.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.14);
    ui.painter().rect_filled(r, 9.0, RAISED.lerp_to_gamma(HOVER, h));
    let c = pos2(r.left() + 18.0, r.center().y);
    ui.painter().circle_stroke(c, 7.0 + h, Stroke::new(1.5, REC.gamma_multiply(0.5 + 0.5 * h)));
    ui.painter().circle_filled(c, 4.0 + 0.6 * h, REC);
    ui.painter().galley(pos2(r.left() + 31.0, r.center().y - g.size().y * 0.5), g, TEXT);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Record")));
    if resp.on_hover_text(format!("{}\nCtrl+R", tr("Opens the small recorder"))).clicked() { ed.record(); }
}
/// Films that are being written: a ring that fills.
fn jobs(ui: &mut Ui, ed: &mut Editor) {
    if ed.jobs.is_empty() { return; }
    let (k, left, n, who) = { let j = &ed.jobs[0]; (j.share().clamp(0.0, 1.0), j.left(), ed.jobs.len(), j.progress.maker.lock().unwrap().clone()) };
    let text = if n > 1 { format!("{:.0}%  ({n})", k * 100.0) } else { format!("{:.0}%", k * 100.0) };
    let g = ui.painter().layout_no_wrap(text, bold(12.5), TEXT);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 44.0, 32.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(r, 9.0, RAISED.lerp_to_gamma(HOVER, h));
    ring(ui.painter(), pos2(r.left() + 18.0, r.center().y), 8.0, 3.0, k, GOOD);
    ui.painter().galley(pos2(r.left() + 33.0, r.center().y - g.size().y * 0.5), g, TEXT);
    ui.ctx().request_repaint_after(Duration::from_millis(120));
    popup(&resp, 260.0, |ui| {
        let mut stop = None;
        for (i, j) in ed.jobs.iter().enumerate() {
            ui.label(egui::RichText::new(j.order.path.file_name().unwrap_or_default().to_string_lossy()).font(bold(13.0)));
            let (b, _) = ui.allocate_exact_size(vec2(260.0, 6.0), Sense::hover());
            ui.painter().rect_filled(b, 3.0, RAISED);
            ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(b.width() * j.share().clamp(0.0, 1.0), 6.0)), 3.0, GOOD);
            ui.horizontal(|ui| { let s = j.left().map_or(tr("Starting…").to_string(), |s| if s > 90.0 { format!("{} {:.0} min", tr("about"), s / 60.0) } else { format!("{} {:.0} s", tr("about"), s.max(1.0)) }); note(ui, &s); if i == 0 && !who.is_empty() { note(ui, &format!("·  {who}")); } ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if button(ui, None, tr("Stop"), false).clicked() { stop = Some(i) }); });
        }
        if let Some(i) = stop { ed.jobs[i].stop(); ui.close(); }
    });
    let _ = left;
}
pub fn ring(p: &egui::Painter, c: Pos2, r: f32, w: f32, k: f32, col: Color32) {
    p.circle_stroke(c, r, Stroke::new(w, HOVER));
    let n = (k * 40.0).ceil() as usize;
    if n > 0 { let v: Vec<Pos2> = (0..=n).map(|i| { let a = (i as f32 / n as f32 * k - 0.25) * std::f32::consts::TAU; c + vec2(a.cos(), a.sin()) * r }).collect(); p.add(egui::Shape::line(v, Stroke::new(w, col))); }
}
pub const SHAPES_OF: [(&str, u32, u32, Icon, &str); 5] = [("16:9", 16, 9, WIDE, "YouTube, Steam"), ("9:16", 9, 16, PHONE, "TikTok, Shorts, Reels"), ("1:1", 1, 1, MAXIMIZE, "Square posts"), ("4:5", 4, 5, TALL, "Instagram, Facebook"), ("21:9", 21, 9, WIDE, "Wide like a cinema")];
fn shape(ui: &mut Ui, ed: &mut Editor) {
    let p = ed.p().clone();
    let r = p.w as f32 / p.h as f32;
    let now = SHAPES_OF.iter().find(|s| (s.1 as f32 / s.2 as f32 - r).abs() < 0.02);
    let text = format!("{}   {} × {}   {} fps", now.map_or("", |n| n.0), p.w, p.h, (p.fps.f() * 100.0).round() / 100.0);
    let g = ui.painter().layout_no_wrap(text.trim().into(), font(12.5), DIM);
    let (b, resp) = ui.allocate_exact_size(vec2(g.size().x + 28.0, 28.0), Sense::click());
    let b = Rect::from_center_size(b.center(), vec2(g.size().x + 28.0, 28.0));
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
    ui.painter().rect_filled(b, 8.0, RAISED.gamma_multiply(h));
    ui.painter().galley_with_override_text_color(pos2(b.left() + 9.0, b.center().y - g.size().y * 0.5), g, DIM.lerp_to_gamma(TEXT, h));
    DOWN.live(ui.painter(), &resp, pos2(b.right() - 10.0, b.center().y), 12.0, false, DIM);
    popup(&resp, 280.0, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let side = p.w.min(p.h);
        let resize = |ed: &mut Editor, a: u32, b: u32, side: u32| { let (w, h) = if a >= b { ((side * a / b) & !1, side) } else { (side, (side * b / a) & !1) }; ed.change(tr("Size of the film"), None, |p| (p.w, p.h) = (w, h)); };
        for (n, a, b, i, d) in SHAPES_OF { if item_on(ui, Some(i), &format!("{n}   {}", tr(d)), "", now.is_some_and(|x| x.0 == n)).clicked() { resize(ed, a, b, side); } }
        rule(ui);
        let (a, b) = now.map_or((p.w, p.h), |n| (n.1, n.2));
        let mut s = side;
        if pick(ui, &mut s, &[(720, "720"), (1080, "1080"), (1440, "1440"), (2160, "4K")], 280.0) { resize(ed, a, b, s); }
        ui.add_space(4.0);
        let mut f = p.fps.f().round() as i32;
        if pick(ui, &mut f, &[(24, "24"), (25, "25"), (30, "30"), (50, "50"), (60, "60")], 280.0) { ed.change(tr("Frame rate"), None, |p| p.fps = Fps::new(f)); }
        note(ui, tr("Pictures per second"));
    });
}
fn menu(ui: &mut Ui, ed: &mut Editor) {
    let b = tool(ui, MENU, false, 32.0, tr("Menu"));
    popup(&b, 250.0, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let mut close = false;
        let mut go = |ui: &mut Ui, i: Icon, n: &'static str, k: &str| { let c = item(ui, Some(i), tr(n), k).clicked(); close |= c; c };
        if go(ui, NEW, "New project…", "Ctrl+N") { ed.dialog = Some(Dialog::New); }
        if go(ui, FOLDER, "Open…", "Ctrl+O") { ed.next(After::Pick); }
        if ed.open.is_some() {
            if go(ui, SAVE, "Save", "Ctrl+S") { ed.save(); }
            if go(ui, COPY, "Save as…", "Ctrl+Shift+S") { ed.pick(Pick::SaveAs); }
            rule(ui);
            if go(ui, PLUS, "Add files…", "Ctrl+I") { ed.pick(Pick::Media(Goal::Keep)); }
            if go(ui, IMAGE, "Save this picture", "") { ed.still(); }
            if go(ui, EXPORT, "Export…", "Ctrl+E") { ed.ask_export(); }
            rule(ui);
            if go(ui, LEFT, "Back to the start", "") { ed.next(After::Home); }
        }
        if go(ui, RECORD, "Record…", "Ctrl+R") { ed.record(); }
        rule(ui);
        if go(ui, KEYBOARD, "Shortcuts", "F1") { ed.dialog = Some(Dialog::Keys); }
        if go(ui, WAND, "Connect to AI", "") { ed.connect_ai(); }
        if go(ui, SETTINGS, "Settings", "Ctrl+,") { ed.dialog = Some(Dialog::Settings); }
        if close { ui.close(); }
    });
}
impl Editor {
    /// The picture under the playhead as a file, in the size of the film.
    pub fn still(&mut self) {
        let p = self.p().clone();
        let dir = self.set.folder.clone().unwrap_or_else(store::videos);
        let mut n = 1;
        let path = loop { let f = dir.join(format!("{} {n:02}.png", p.name)); if !f.exists() { break f; } n += 1; };
        let o = export::Order { kind: export::Kind::Picture, pack: export::Pack::H264, w: p.w, h: p.h, fps: p.fps, mbit: 0.0, look: 0, kbit: 0, range: Some((self.t, self.t + 1)), path };
        let w = self.st.wake.clone();
        self.jobs.push(export::Task::start(self.st.gpu.clone(), p, o, move || w()));
    }
}
