//! The box in which people write a shader of their own. It works at once, and a mistake never spoils the picture.
use super::*;
use crate::ui::{icons::*, theme::*, widgets::*};
use egui::{Align2, Color32, Id as Eid, Rect, Sense, Stroke, StrokeKind, pos2, text::{LayoutJob, TextFormat}, vec2};
use outtake_render::shader;

const WORDS_OF: &[&str] = &["shader_type", "canvas_item", "render_mode", "uniform", "void", "float", "int", "bool", "vec2", "vec3", "vec4", "mat2", "mat3", "mat4", "sampler2D", "const", "if", "else", "for", "while", "return", "break", "continue", "true", "false", "in", "out", "inout", "discard"];
const GIVEN: &[&str] = &["COLOR", "UV", "TIME", "TEXTURE", "TEXTURE_PIXEL_SIZE", "SCREEN_TEXTURE", "SCREEN_UV", "SCREEN_PIXEL_SIZE", "FRAGCOORD", "PI", "TAU"];
fn paint(s: &str) -> LayoutJob {
    let mut j = LayoutJob::default();
    let mut put = |s: &str, c: Color32| j.append(s, 0.0, TextFormat { font_id: mono(12.5), color: c, line_height: Some(18.0), ..Default::default() });
    let (faint, key, num, given) = (Color32::from_rgb(116, 122, 126), Color32::from_rgb(236, 138, 120), Color32::from_rgb(230, 190, 110), Color32::from_rgb(122, 196, 190));
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        let run = |f: &dyn Fn(char) -> bool| rest.find(|c| !f(c)).unwrap_or(rest.len());
        let (n, col) = if rest.starts_with("//") { (rest.find('\n').unwrap_or(rest.len()), faint) }
            else if rest.starts_with("/*") { (rest.find("*/").map_or(rest.len(), |i| i + 2), faint) }
            else if c.is_ascii_digit() { (run(&|c| c.is_ascii_alphanumeric() || c == '.'), num) }
            else if c.is_alphabetic() || c == '_' { let n = run(&|c| c.is_alphanumeric() || c == '_'); let w = &rest[..n]; (n, if WORDS_OF.contains(&w) { key } else if GIVEN.contains(&w) { given } else { TEXT }) }
            else { (run(&|x| !x.is_alphanumeric() && x != '_' && x != '/').max(c.len_utf8()), DIM) };
        put(&rest[..n], col);
        rest = &rest[n..];
    }
    j
}
/// Puts a new program in. What was set before stays with the uniforms that keep their name.
pub fn put(ed: &mut Editor, clip: Id, fx: Id, code: &str) {
    let new = shader::knobs(code);
    ed.edit(tr("Shader"), clip, Some(key(("code", fx))), |c| if let Some(f) = c.fx.iter_mut().find(|f| f.id == fx) {
        let old = shader::knobs(&f.text);
        f.p = new.iter().flat_map(|k| { let was = old.iter().find(|o| o.name == k.name && o.def.len() == k.def.len()).map(|o| o.at); k.def.iter().enumerate().map(|(i, d)| was.and_then(|w| f.p.get(w + i).cloned()).unwrap_or((*d).into())).collect::<Vec<Anim>>() }).collect();
        f.text = code.into();
    });
}
pub fn show(ctx: &egui::Context, ed: &mut Editor, full: Rect) {
    let Some((clip, fx)) = ed.code else { return };
    let text = ed.open.as_ref().and_then(|o| o.p.clip(clip)).and_then(|c| c.fx.iter().find(|f| f.id == fx)).map(|f| f.text.clone());
    let Some(text) = text else { ed.code = None; return };
    let id = Eid::unique(("code", fx));
    let k = motion::enter(ctx, id.with(ctx.data(|d| d.get_temp::<u32>(id.with("nth"))).unwrap_or(0)), 0.0, 0.22);
    let size = vec2(620.0f32.min(full.width() - 340.0), (ed.set.timeline + 46.0).clamp(300.0, full.height() - 120.0));
    let mut away = false;
    egui::Area::new(id).order(egui::Order::Middle).default_pos(pos2(full.left() + library::RAIL + 10.0, full.bottom() - size.y - 12.0)).constrain_to(full).show(ctx, |ui| {
        ui.set_opacity(k);
        let (r, _) = ui.allocate_exact_size(size, Sense::click());
        ui.painter().add(shadow().as_shape(r, 12.0));
        ui.painter().rect_filled(r, 12.0, PANEL);
        ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0, HOVER), StrokeKind::Inside);
        CODE.paint(ui.painter(), pos2(r.left() + 20.0, r.top() + 21.0), 16.0, false, TEXT);
        ui.painter().text(pos2(r.left() + 36.0, r.top() + 21.0), Align2::LEFT_CENTER, tr("Your own shader"), bold(13.5), TEXT);
        let mut top = ui.new_child(egui::UiBuilder::new().id_salt("top").max_rect(Rect::from_min_max(r.min + vec2(12.0, 6.0), pos2(r.right() - 8.0, r.top() + 38.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        if small(&mut top, X, false, tr("Close")).clicked() { away = true; }
        if small(&mut top, FOLDER, false, tr("Open a .gdshader file…")).clicked() { ed.pick(Pick::Shader(clip, fx)); }
        // What stands here may be broken; the clip keeps the last one that worked.
        let draft: Option<(String, String)> = ui.data(|d| d.get_temp(id.with("draft")));
        let mut s = draft.filter(|d| d.1 == text).map_or(text.clone(), |d| d.0);
        let wrong = shader::check(&s).err();
        let foot = 40.0;
        let page = Rect::from_min_max(r.min + vec2(10.0, 42.0), r.max - vec2(10.0, foot));
        ui.painter().rect_filled(page, 8.0, STAGE);
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("page").max_rect(page.shrink(6.0)));
        egui::ScrollArea::both().auto_shrink([false, false]).show(&mut u, |ui| {
            let bad = wrong.as_ref().and_then(|w| w.strip_prefix("Line ")).and_then(|w| w.split(':').next()?.parse::<usize>().ok());
            let y = ui.cursor().top();
            for n in 0..s.lines().count().max(1) + 1 { let c = pos2(ui.cursor().left() + 22.0, y + 18.0 * n as f32 + 9.0); if bad == Some(n + 1) { ui.painter().rect_filled(Rect::from_min_size(pos2(page.left(), c.y - 9.0), vec2(page.width(), 18.0)), 0.0, REC.gamma_multiply(0.16)); } ui.painter().text(c, Align2::RIGHT_CENTER, (n + 1).to_string(), mono(11.0), if bad == Some(n + 1) { REC } else { FAINT }); }
            ui.horizontal_top(|ui| {
                ui.add_space(32.0);
                let mut lay = |ui: &egui::Ui, t: &dyn egui::TextBuffer, _: f32| { let mut j = paint(t.as_str()); j.wrap.max_width = f32::INFINITY; ui.fonts_mut(|f| f.layout_job(j)) };
                let e = ui.add(egui::TextEdit::multiline(&mut s).id(id.with("edit")).code_editor().frame(egui::Frame::NONE).desired_width(f32::INFINITY).desired_rows(18).layouter(&mut lay));
                if e.changed() {
                    let ok = shader::check(&s).is_ok();
                    if ok { put(ed, clip, fx, &s); }
                    ui.data_mut(|d| d.insert_temp(id.with("draft"), (s.clone(), if ok { s.clone() } else { text.clone() })));
                }
            });
        });
        let y = r.bottom() - foot * 0.5;
        match &wrong {
            Some(w) => { WARNING.paint(ui.painter(), pos2(r.left() + 20.0, y), 14.0, false, WARN); let w = library::shorten(ui, w, size.x - 60.0, 12.0); ui.painter().text(pos2(r.left() + 34.0, y), Align2::LEFT_CENTER, w, font(12.0), TEXT); }
            None => { CHECK.paint(ui.painter(), pos2(r.left() + 20.0, y), 14.0, false, GOOD); ui.painter().text(pos2(r.left() + 34.0, y), Align2::LEFT_CENTER, tr("Works. Uniforms are the sliders on the right, and can have keys."), font(12.0), DIM); }
        }
    });
    if away { ed.code = None; }
}
