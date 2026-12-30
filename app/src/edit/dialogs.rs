//! What stands in the middle and wants an answer.
use super::*;
use crate::{i18n::Lang, ui::icons::*};
use egui::{Color32, Sense, Stroke, StrokeKind, Ui};
use outtake_engine::export::{Kind, Order as Job, PRESETS, Pack};

pub struct Export { pub order: Job, pub preset: usize, name: String, part: bool, room: Option<u64>, look: Option<Instant>, pub replace:Option<outtake_engine::export::OutputStamp> }
impl Export {
    pub fn new(ed: &Editor) -> Export {
        let i = PRESETS.iter().position(|p| p.id == ed.set.export).unwrap_or(0);
        // A tall film goes to phones, a wide one to YouTube, unless chosen otherwise before.
        let p = ed.p();
        let i = match (PRESETS[i].id, p.h > p.w) { ("youtube" | "steam", true) => 1, ("tiktok", false) => 0, _ => i };
        let mut e = Export { order: Job::from(p, &PRESETS[i], PathBuf::new()), preset: i, name: p.name.clone(), part: false, room: None, look: None, replace:None };
        e.set(ed, i);
        e
    }
    fn set(&mut self, ed: &Editor, i: usize) {
        let dir = ed.set.folder.clone().filter(|d| d.is_dir()).or_else(|| ed.open.as_ref().and_then(|o| o.path.as_ref()?.parent().map(Into::into))).unwrap_or_else(store::videos);
        self.preset = i;
        self.order = Job::from(ed.p(), &PRESETS[i], PathBuf::new());
        self.order.path = free(&dir, &self.name, self.order.ext());
        self.look = None; self.replace=None;
    }
}
/// A name that isn't taken yet.
fn free(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let name: String = name.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { ' ' } else { c }).collect();
    let name = name.trim();
    let name = if name.is_empty() { "Film" } else { name };
    let f = dir.join(format!("{name}.{ext}"));
    if !f.exists() { return f; }
    (2..).map(|n| dir.join(format!("{name} {n}.{ext}"))).find(|f| !f.exists()).unwrap()
}
enum Then { Stay, Close, Do(Box<dyn FnOnce(&mut Editor)>) }
use Then::*;
fn go(f: impl FnOnce(&mut Editor) + 'static) -> Then { Do(Box::new(f)) }

// The common shell has fixed content geometry, so its top-left can be
// computed from the current viewport rather than egui's previous measured
// area size. This matters on the very first frame after a DPI/scale change.
fn settings_shell(full: Rect) -> (f32, f32, egui::Pos2) {
    let width = 440.0_f32.min((full.width() - 66.0).max(300.0));
    let height = (full.height() - 100.0).clamp(100.0, 520.0);
    let outer = vec2(width + 46.0, height + 46.0); // frame margins and stroke
    (width, height, full.center() - outer * 0.5)
}

pub fn show(ctx: &egui::Context, ed: &mut Editor, full: Rect) {
    let Some(mut d) = ed.dialog.take() else { return };
    // Settings and AI are pages of one persistent dialog, not new windows.
    // Reusing the area id preserves its measured size and input layer on a page change.
    let configured = matches!(&d, Dialog::Settings | Dialog::Ai(_));
    let kind = if configured { std::mem::discriminant(&Dialog::Settings) } else { std::mem::discriminant(&d) };
    let k = if configured { 1.0 } else { motion::enter(ctx, Eid::unique(("dialog", kind)), 0.0, 0.2) };
    let popup_was_open = egui::Popup::is_any_open(ctx);
    let shade = egui::Area::new(Eid::unique("shade")).order(Order::Foreground).fade_in(!configured).fixed_pos(full.min).show(ctx, |ui| {
        if configured && ui.is_sizing_pass() { ctx.request_discard("Measure settings veil"); }
        let (r, resp) = ui.allocate_exact_size(full.size(), Sense::click_and_drag());
        ui.painter().rect_filled(r, 12.0, Color32::from_black_alpha((150.0 * k) as u8));
        resp
    }).inner;
    let (settings_width, settings_height, settings_origin) = settings_shell(full);
    let w = match &d { Dialog::Export(_) => 760.0, Dialog::Keys => 680.0, Dialog::Settings | Dialog::Ai(_) => settings_width, _ => 400.0 };
    let mut then = Stay;
    let r = egui::Area::new(Eid::unique(("dialog-body", kind))).order(Order::Foreground).fade_in(!configured)
        .pivot(if configured { Align2::LEFT_TOP } else { Align2::CENTER_CENTER })
        .constrain(!configured)
        .fixed_pos(if configured { settings_origin } else { full.center() + vec2(0.0, 14.0 * (1.0 - k)) }).show(ctx, |ui| {
        if configured && ui.is_sizing_pass() { ctx.request_discard("Measure settings dialog"); }
        ui.set_opacity(k);
        card().inner_margin(22).corner_radius(18).show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if configured {
                let inner = w - 10.0;
                let height = settings_height;
                let top = ui.cursor().top();
                let ai = matches!(&d, Dialog::Ai(_));
                if let Dialog::Ai(s) = &mut d { s.poll(ctx, ed); }
                let confirming = matches!(&d, Dialog::Ai(s) if s.confirming());
                let pending = matches!(&d, Dialog::Ai(s) if s.pending());
                let configured = matches!(&d, Dialog::Ai(s) if s.configured());
                head(ui, if ai { tr("AI / MCP") } else { tr("Settings") });
                let scroll_height = (height - (ui.cursor().top() - top) - 42.0).max(40.0);
                let mut scroll = egui::ScrollArea::vertical().id_salt(if confirming { "ai-confirmation" } else if pending { "ai-progress" } else if configured { "ai-result" } else if ai { "ai-page" } else { "settings-page" })
                    .min_scrolled_height(scroll_height).max_height(scroll_height).auto_shrink([false, false]);
                if matches!(&d, Dialog::Ai(s) if s.reveal_confirmation()) { scroll = scroll.vertical_scroll_offset(0.0); }
                scroll.show(ui, |ui| {
                        ui.set_width(inner);
                        if let Dialog::Ai(s) = &mut d { ai_setup::show(ui, ed, s, inner); }
                        else { settings(ui, ed, inner); }
                    });
                ui.allocate_ui_with_layout(vec2(w, 34.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Dialog::Ai(s) = &mut d {
                        if ai_setup::footer(ui, ed, s) { then = Close; }
                    } else {
                        let done = button(ui, None, tr("Done"), true).clicked();
                        let enter = !popup_was_open && !ui.ctx().egui_wants_keyboard_input()
                            && ui.input(|i| i.key_pressed(Key::Enter));
                        if done || enter { then = Close; }
                    }
                });
            } else {
                egui::ScrollArea::vertical().min_scrolled_height(full.height() - 100.0).max_height(full.height() - 100.0).show(ui, |ui| { ui.set_width(w); then = body(ui, ed, &mut d, w); });
            }
        });
    }).response;
    // Escape/outside click dismisses only the topmost overlay, never both pages.
    if !egui::Popup::is_any_open(ctx) { ctx.move_to_top(r.layer_id); }
    if !popup_was_open && (shade.clicked() || ctx.input(|i| i.key_pressed(Key::Escape))) && !matches!(&d, Dialog::Ai(s) if s.applying()) && matches!(then, Stay) && !egui::Popup::is_any_open(ctx) { then = Close; }
    match then { Stay => if ed.dialog.is_none() { ed.dialog = Some(d) }, Close => {} Do(f) => f(ed) }
}
fn head(ui: &mut Ui, text: &str) { ui.label(egui::RichText::new(text).font(bold(20.0))); ui.add_space(4.0); }
/// Buttons at the bottom right; the last one is what Enter does.
fn foot(ui: &mut Ui, cancel: bool, main: &str, on: bool) -> (bool, bool) {
    ui.add_space(8.0);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let typing = ui.ctx().egui_wants_keyboard_input();
        let a = ui.add_enabled_ui(on, |ui| button(ui, None, main, true)).inner.clicked() || on && !typing && ui.input(|i| i.key_pressed(Key::Enter));
        let c = cancel && button(ui, None, tr("Cancel"), false).clicked();
        (a, c)
    }).inner
}
fn body(ui: &mut Ui, ed: &mut Editor, d: &mut Dialog, w: f32) -> Then {
    match d {
        Dialog::Export(e) => export(ui, ed, e, w),
        Dialog::Settings | Dialog::Ai(_) => Stay,
        Dialog::Keys => { keys(ui, w); if foot(ui, false, tr("Done"), true).0 { Close } else { Stay } }
        Dialog::New => {
            head(ui, tr("New project"));
            let mut out = Stay;
            for (n, a, b, i, d) in bar::SHAPES_OF { if item(ui, Some(i), &format!("{n}   {}", tr(d)), "").clicked() { let (x, y) = if a >= b { ((1080 * a / b) & !1, 1080) } else { (1080, (1080 * b / a) & !1) }; out = go(move |ed| ed.next(After::New(x, y))); } }
            if foot(ui, true, tr("Wide video"), true).1 { return Close; }
            out
        }
        Dialog::Lost => Close,
        Dialog::QuitExport => { head(ui,tr("Stop the export?")); note(ui,tr("The incomplete output will be discarded. Your project stays intact.")); match foot(ui,true,tr("Stop and quit"),true){(true,_)=>go(|ed|{for job in &ed.jobs{job.stop();}ed.next(After::Quit);}),(_,true)=>Close,_=>Stay} },
        Dialog::Unsaved(a) => {
            head(ui, tr("Save it first?"));
            note(ui, &format!("“{}” {}", ed.p().name, tr("has changes that are not saved.")));
            ui.add_space(8.0);
            let a = a.clone();
            let mut then = Stay;
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, Some(SAVE), tr("Save"), true).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) { let a = a.clone(); then = go(move |ed| ed.save_then(a)); }
                if button(ui, None, tr("Don't save"), false).clicked() { let a = a.clone(); then = go(move |ed| ed.then(a)); }
                if button(ui, None, tr("Cancel"), false).clicked() { then = Close; }
            });
            then
        }
    }
}
fn number(ui: &mut Ui, v: &mut u32, w: f32, id: &str) -> bool {
    let id = Eid::unique(("number", id));
    let focus = ui.memory(|m| m.has_focus(id));
    let mut s: String = if focus { ui.data(|d| d.get_temp(id)).unwrap_or_else(|| v.to_string()) } else { v.to_string() };
    let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
    ui.painter().rect_filled(r, 8.0, RAISED);
    let e = ui.put(r.shrink2(vec2(9.0, 6.0)), egui::TextEdit::singleline(&mut s).id(id).frame(egui::Frame::NONE).font(bold(13.0)).char_limit(5));
    let mut hit = false;
    if e.changed() { if let Ok(n) = s.trim().parse::<u32>() && n >= 16 { *v = n.min(8192) & !1; hit = true; } }
    ui.data_mut(|d| d.insert_temp(id, s));
    hit
}
fn export(ui: &mut Ui, ed: &mut Editor, e: &mut Export, w: f32) -> Then {
    head(ui, tr("Export"));
    let p = ed.p().clone();
    let mut out = Stay;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 22.0;
        ui.vertical(|ui| {
            ui.set_width(318.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            let icons = [TV, PHONE, GAME, IMAGE, DISK, IMAGES, MUSIC];
            for (i, s) in PRESETS.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(318.0, 50.0), Sense::click());
                let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
                let k = motion::ease(ui.ctx(), resp.id.with("on"), e.preset == i, 0.16);
                ui.painter().rect_filled(r, 11.0, RAISED.gamma_multiply(0.45 + 0.4 * h).lerp_to_gamma(ON, k));
                let c = TEXT.lerp_to_gamma(ON_TEXT, k);
                icons[i].live(ui.painter(), &resp, pos2(r.left() + 25.0, r.center().y), 20.0, e.preset == i, c);
                ui.painter().text(pos2(r.left() + 50.0, r.center().y - 9.0), Align2::LEFT_CENTER, tr(s.name), bold(13.5), c);
                let a = library::shorten(ui, tr(s.about), 256.0, 11.5);
                ui.painter().text(pos2(r.left() + 50.0, r.center().y + 10.0), Align2::LEFT_CENTER, a, font(11.5), DIM.lerp_to_gamma(ON_TEXT.gamma_multiply(0.75), k));
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, e.preset == i, tr(s.name)));
                if resp.clicked() { e.set(ed, i); ed.set.export = s.id.into(); }
            }
        });
        ui.vertical(|ui| {
            let w = w - 318.0 - 22.0;
            ui.set_width(w);
            let o = &mut e.order;
            title(ui, tr("Name"));
            let mut n = e.name.clone();
            let r = egui::Frame::new().fill(RAISED).corner_radius(9).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| ui.add(egui::TextEdit::singleline(&mut n).desired_width(w - 20.0).frame(egui::Frame::NONE).font(font(13.5)))).inner;
            if r.changed() { e.name = n; let dir = o.path.parent().map(PathBuf::from).unwrap_or_default(); o.path = free(&dir, &e.name, o.ext()); e.replace=None; }
            ui.horizontal(|ui| { let d = o.path.parent().unwrap_or(Path::new("")).to_string_lossy().to_string(); FOLDER.paint(ui.painter(), pos2(ui.cursor().left() + 8.0, ui.cursor().top() + 12.0), 14.0, false, DIM); ui.add_space(18.0); let s = library::shorten(ui, &d, w - 130.0, 12.0); note(ui, &s); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if button(ui, None, tr("Change…"), false).clicked() { ed.dialog = None; out = Do(Box::new(|_| {})); }); });
            if o.kind == Kind::Film || o.kind == Kind::Gif {
                ui.add_space(2.0);
                title(ui, tr("Size"));
                ui.horizontal(|ui| {
                    let k = p.w as f64 / p.h as f64;
                    let (a, b) = (o.w, o.h);
                    if number(ui, &mut o.w, 74.0, "w") && o.w != a { o.h = ((o.w as f64 / k).round() as u32).max(16) & !1; }
                    note(ui, "×");
                    if number(ui, &mut o.h, 74.0, "h") && o.h != b { o.w = ((o.h as f64 * k).round() as u32).max(16) & !1; }
                    if o.kind == Kind::Film { let mut s = o.w.min(o.h); if pick(ui, &mut s, &[(720, "720"), (1080, "1080"), (1440, "1440"), (2160, "4K")], w - 206.0) { let (x, y) = if p.w >= p.h { (((s as f64 * k) as u32) & !1, s) } else { (s, ((s as f64 / k) as u32) & !1) }; (o.w, o.h) = (x, y); } }
                });
                ui.horizontal(|ui| {
                    let mut f = o.fps.f().round() as i32;
                    let all: &[(i32, &str)] = if o.kind == Kind::Gif { &[(10, "10"), (15, "15"), (20, "20"), (25, "25"), (33, "33")] } else { &[(24, "24"), (25, "25"), (30, "30"), (50, "50"), (60, "60")] };
                    if pick(ui, &mut f, all, 220.0) { o.fps = Fps::new(f); }
                    note(ui, tr("pictures per second"));
                });
            }
            if o.kind == Kind::Film {
                ui.add_space(2.0);
                title(ui, tr("Quality"));
                let mut q = o.mbit;
                let auto = q == 0.0;
                let mut m = auto;
                if pick(ui, &mut m, &[(false, tr("Fixed size")), (true, tr("As good as it gets"))], w) { q = if m { 0.0 } else { 16.0 }; }
                if !m { slide(ui, &mut q, Slide { name: tr("Data"), min: 1.0, max: 120.0, curve: true, show: &|v| format!("{v:.0} Mbit/s") }, w); }
                o.mbit = q;
                ui.horizontal(|ui| { pick(ui, &mut o.pack, &[(Pack::H264, "H.264"), (Pack::Hevc, "H.265"), (Pack::Av1, "AV1")], 210.0); note(ui, match o.pack { Pack::H264 => tr("plays everywhere"), Pack::Hevc => tr("smaller, needs your graphics card"), Pack::Av1 => tr("smallest, needs a new graphics card") }); });
            }
            if !p.marks.is_empty() || !ed.sel.is_empty() {
                let r = part(ed, &p);
                ui.add_enabled_ui(r.is_some(), |ui| toggle(ui, &mut e.part, tr("Only the chosen clips")));
                o.range = if e.part { r } else { None };
            }
            ui.add_space(4.0);
            let long = o.range.map_or(p.end(), |r| r.1 - r.0);
            let size = o.guess(long);
            if e.look.is_none_or(|t| t.elapsed().as_secs() > 3) { e.room = store::room(&o.path); e.look = Some(Instant::now()); }
            let g = |b: u64| if b > 1 << 30 { format!("{:.1} GB", b as f64 / (1u64 << 30) as f64) } else { format!("{:.0} MB", (b as f64 / (1u64 << 20) as f64).max(1.0)) };
            let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
            ui.painter().rect_filled(r, 9.0, STAGE);
            ui.painter().text(pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, format!("{}   ·   {} {}", short(long + SEC / 2), tr("about"), g(size)), bold(13.0), TEXT);
            let tight = e.room.is_some_and(|f| f < size + (200 << 20));
            if let Some(f) = e.room { ui.painter().text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, format!("{} {}", g(f), tr("free")), font(12.0), if tight { WARN } else { DIM }); }
            let most = PRESETS[e.preset].most;
            if most > 0.0 && secs(long) > most { ui.horizontal(|ui| { let (d, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover()); WARNING.paint(ui.painter(), d.center(), 14.0, false, WARN); note(ui, &format!("{} {}", tr("Longer than this place takes:"), short(from_secs(most)))); }); }
            if tight { ui.horizontal(|ui| { let (d, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover()); WARNING.paint(ui.painter(), d.center(), 14.0, false, WARN); note(ui, tr("The disk is almost full")); }); }
        });
    });
    if matches!(out, Do(_)) { let keep = Export { order: e.order.clone(), preset: e.preset, name: e.name.clone(), part: e.part, room: None, look: None, replace:None }; return go(move |ed| { ed.dialog = Some(Dialog::Export(Box::new(keep))); ed.pick(Pick::Export); }); }
    let exists=std::fs::symlink_metadata(&e.order.path).is_ok();
    let stamp=export::output_stamp(&e.order.path);
    if e.replace!=stamp { e.replace=None; }
    if exists {
        if stamp.is_some() {
            let mut replace=e.replace.is_some();
            if toggle(ui,&mut replace,tr("Replace the existing output")).changed(){e.replace=if replace{stamp.clone()}else{None};}
        }else{note(ui,tr("Destination is not a regular file. Choose a new name."));}
    }
    let can=ed.jobs.is_empty() && (!exists || e.replace.is_some());
    match foot(ui, true, tr("Export"), can) {
        (true, _) => { let o = e.order.clone(); let replace=e.replace.clone(); go(move |ed| { ed.set.folder = o.path.parent().map(Into::into); let w = ed.st.wake.clone(); let p = ed.p().clone(); if let Some((_, job))=&ed.light {job.stop();} ed.jobs.push(export::Task::start_replace(ed.st.gpu.clone(), p, o, replace, move || w())); }) }
        (_, true) => Close,
        _ => Stay,
    }
}
fn part(ed: &Editor, p: &Project) -> Option<(T, T)> { let v: Vec<&Arc<Clip>> = p.clips().filter(|c| ed.sel.contains(&c.id)).collect(); Some((v.iter().map(|c| c.at).min()?, v.iter().map(|c| c.end()).max()?)) }

/// The same 30-point field used for the sound device and linked settings pages.
pub(super) fn settings_field(ui: &mut Ui, icon: Icon, label: &str, end: Icon, w: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered() && ui.is_enabled(), 0.12);
    ui.painter().rect_filled(r, 8.0, RAISED.lerp_to_gamma(HOVER, h));
    icon.live(ui.painter(), &resp, pos2(r.left() + 17.0, r.center().y), 15.0, false, DIM);
    let s = library::shorten(ui, label, w - 70.0, 13.0);
    ui.painter().with_clip_rect(r.shrink2(vec2(30.0, 0.0)).intersect(ui.clip_rect()))
        .text(pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, s, font(13.0), TEXT);
    end.live(ui.painter(), &resp, pos2(r.right() - 15.0, r.center().y), 12.0, false, DIM);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    resp
}
fn settings(ui: &mut Ui, ed: &mut Editor, w: f32) {
    title(ui, tr("Language"));
    if pick(ui, &mut ed.set.lang, &[(Lang::En, "English"), (Lang::Vi, "Tiếng Việt")], w) { i18n::set(ed.set.lang); }
    ui.add_space(6.0);
    title(ui, tr("AI / MCP"));
    if settings_field(ui, LINK, tr("Connect to AI"), RIGHT, w).clicked() { ed.connect_ai(); }
    ui.add_space(6.0);
    title(ui, tr("Look"));
    toggle(ui, &mut ed.set.large, tr("Everything larger"));
    if toggle(ui, &mut ed.set.calm, tr("Less movement")).changed() { motion::set_calm(ed.set.calm); }
    ui.add_space(6.0);
    title(ui, tr("Sound"));
    let id = Eid::unique("speakers");
    let list = ui.data(|d| d.get_temp::<Arc<Vec<outtake_sound::device::Device>>>(id)).unwrap_or_else(|| { let l = Arc::new(outtake_sound::device::list(false)); ui.data_mut(|d| d.insert_temp(id, l.clone())); l });
    let now = list.iter().find(|d| d.id == ed.set.speaker).map_or(tr("As the computer has it").to_string(), |d| d.name.clone());
    let resp = settings_field(ui, VOLUME, &now, DOWN, w);
    popup(&resp, w - 20.0, |ui| { ui.spacing_mut().item_spacing.y = 1.0; let mut set = None; if item_on(ui, None, tr("As the computer has it"), "", ed.set.speaker.is_empty()).clicked() { set = Some(String::new()); } for d in list.iter() { if item_on(ui, None, &d.name, "", d.id == ed.set.speaker).clicked() { set = Some(d.id.clone()); } } if let Some(s) = set { ed.set.speaker = s.clone(); ed.player.output(&s); ui.close(); } });
    toggle(ui, &mut ed.set.taste, tr("Sound while the playhead is pulled"));
    ui.add_space(6.0);
    title(ui, tr("Graphics"));
    if toggle(ui, &mut ed.set.card, tr("The graphics card reads the videos")).changed() { ed.feed.card = ed.set.card; }
    toggle(ui, &mut ed.set.light, tr("Light copies of large films, for a smooth preview"));
    note(ui, &format!("{}{}", ed.st.gpu.name, if ed.st.gpu.soft { format!("  ·  {}", tr("no graphics card found, everything is painted by the processor")) } else { String::new() }));
    ui.add_space(6.0);
    title(ui, tr("When something goes wrong"));
    note(ui, tr("The app keeps a diary of what went wrong. It stays on this computer; copy it when you want to send it to somebody."));
    ui.horizontal(|ui| {
        if button(ui, Some(COPY), tr("Copy the details"), false).clicked() { ui.ctx().copy_text(outtake_core::diary::report()); ed.say(tr("Copied"), false); }
        if button(ui, Some(FOLDER), tr("Open the folder"), false).clicked() { desk::open(&store::data()); }
    });
    ui.add_space(6.0);
    note(ui, &format!("{} {}", brand::NAME, brand::VERSION));
    let _ = (Stroke::NONE, StrokeKind::Inside);
}
pub const KEYS: &[(&str, &[(&str, &str)])] = &[
    ("Watching", &[("Space", "Play and pause"), ("J  K  L", "Back, stop, on; again for faster"), ("← →", "One picture back or on"), ("Shift+← →", "Ten pictures"), ("↑ ↓", "To the cut before or after"), ("Home  End", "To the start or the end"), ("F", "Fill the window"), ("Tab", "Only the picture and the timeline")]),
    ("Cutting", &[("S", "Cut at the playhead"), ("Q  W", "Cut off what is before or after"), ("Delete", "Delete"), ("Shift+Delete", "Delete and close the gap"), ("Ctrl+D", "Duplicate"), ("Ctrl+L", "Link or unlink"), ("V", "Hide or show the clip"), ("M", "Set a mark"), ("T", "Add text"), ("N", "Snapping on or off")]),
    ("With the mouse", &[("Ctrl + wheel", "Closer and further"), ("Shift + wheel", "Sideways"), ("Ctrl while moving", "Make room for the clip"), ("Alt while moving", "Leave a copy behind"), ("Alt+Shift", "Another part of the same film"), ("Ctrl on an edge", "Trim and close the gap"), ("Alt on an edge", "Move the cut between two clips"), ("Right click a number", "Back to how it was")]),
    ("Files", &[("Ctrl+I", "Add files"), ("Ctrl+S", "Save"), ("Ctrl+E", "Export"), ("Ctrl+R", "Record"), ("Ctrl+Z", "Undo"), ("Ctrl+Shift+Z", "Redo"), ("Ctrl+C  Ctrl+V", "Copy and paste"), ("Ctrl+Shift+V", "Paste only the look")]),
];
fn keys(ui: &mut Ui, w: f32) {
    head(ui, tr("Shortcuts"));
    let half = (w - 24.0) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        for side in [[0, 3], [1, 2]] { ui.vertical(|ui| { ui.set_width(half); ui.spacing_mut().item_spacing = vec2(8.0, 4.0); for g in side { let (n, l) = KEYS[g]; title(ui, tr(n)); for (k, s) in l { let (r, _) = ui.allocate_exact_size(vec2(half, 22.0), Sense::hover()); let g = ui.painter().layout_no_wrap((if *k == "Delete" { k } else { i18n::find(k) }).to_string(), bold(11.0), TEXT); let b = Rect::from_min_size(r.min, vec2(g.size().x + 12.0, 20.0)); ui.painter().rect_filled(b, 5.0, RAISED); ui.painter().galley(b.center() - g.size() * 0.5, g, TEXT); ui.painter().text(pos2(r.left() + (b.width() + 9.0).max(118.0), r.center().y - 1.0), Align2::LEFT_CENTER, tr(s), font(12.5), DIM); } ui.add_space(8.0); } }); }
    });
}

#[cfg(test)]
mod shell_tests {
    use super::*;
    #[test]
    fn settings_shell_stays_centered_and_inside_scaled_viewport() {
        for size in [vec2(1400.0, 800.0), vec2(1000.0, 640.0), vec2(1000.0/1.2, 640.0/1.2)] {
            let view = Rect::from_min_size(pos2(0.0, 0.0), size);
            let (w, h, top) = settings_shell(view);
            let outer = Rect::from_min_size(top, vec2(w + 46.0, h + 46.0));
            assert!(view.contains_rect(outer));
            assert!((outer.center() - view.center()).length() < 0.01);
        }
    }
}
