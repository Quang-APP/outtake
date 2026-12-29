//! The few controls the app is made of.
pub use super::motion::Icon;
use super::{motion::ease, theme::*};
use egui::{Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};

fn mix(a: Color32, b: Color32, k: f32) -> Color32 { a.lerp_to_gamma(b, k) }

/// A round-cornered square with a sign in it. White when chosen.
pub fn tool(ui: &mut Ui, icon: Icon, on: bool, size: f32, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let h = ease(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let k = ease(ui.ctx(), resp.id.with("on"), on, 0.16);
    let enabled = ui.is_enabled();
    let bg = mix(mix(PANEL.gamma_multiply(0.0), HOVER, h), ON, k);
    let s = if resp.is_pointer_button_down_on() { 1.0 } else { 0.0 };
    ui.painter().rect_filled(r.shrink(s), size * 0.27, bg);
    icon.live(ui.painter(), &resp, r.center(), size * 0.55, on, mix(if enabled { TEXT } else { DIM.gamma_multiply(0.5) }, ON_TEXT, k));
    named(resp, tip)
}
/// A small sign without a frame.
pub fn small(ui: &mut Ui, icon: Icon, on: bool, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let h = ease(ui.ctx(), resp.id.with("h"), resp.hovered() && ui.is_enabled(), 0.12);
    ui.painter().rect_filled(r, 7.0, HOVER.gamma_multiply(h));
    let c = if !ui.is_enabled() { DIM.gamma_multiply(0.45) } else if on { TEXT } else { mix(DIM, TEXT, h) };
    icon.live(ui.painter(), &resp, r.center(), 16.0, on, c);
    named(resp, tip)
}
fn named(r: Response, tip: &str) -> Response {
    if tip.is_empty() { return r; }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    r.on_hover_ui(|ui| { ui.set_max_width(260.0); match tip.split_once('\n') { Some((a, b)) => { ui.label(egui::RichText::new(a).font(bold(13.0))); ui.label(egui::RichText::new(b).color(DIM)); } None => { ui.label(tip); } } })
}

pub fn button(ui: &mut Ui, icon: Option<Icon>, text: &str, main: bool) -> Response { button_w(ui, icon, text, main, None) }
pub fn button_w(ui: &mut Ui, icon: Option<Icon>, text: &str, main: bool, width: Option<f32>) -> Response {
    let g = ui.painter().layout_no_wrap(text.into(), bold(13.0), Color32::PLACEHOLDER);
    let iw = if icon.is_some() { 22.0 } else { 0.0 };
    let w = width.unwrap_or(g.size().x + iw + 26.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    let h = ease(ui.ctx(), resp.id.with("h"), resp.hovered() && ui.is_enabled(), 0.12);
    let (bg, fg) = if main { (mix(ON, Color32::WHITE, h), ON_TEXT) } else { (mix(RAISED, HOVER, h), TEXT) };
    let (bg, fg) = if ui.is_enabled() { (bg, fg) } else { (bg.gamma_multiply(0.45), fg.gamma_multiply(0.45)) };
    ui.painter().rect_filled(if resp.is_pointer_button_down_on() { r.shrink(0.7) } else { r }, 9.0, bg);
    let x = r.center().x - (g.size().x + iw) * 0.5;
    if let Some(i) = icon { i.live(ui.painter(), &resp, pos2(x + 7.0, r.center().y), 16.0, main, fg); }
    ui.painter().galley(pos2(x + iw, r.center().y - g.size().y * 0.5), g, fg);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    resp
}

/// A row in a menu.
pub fn item(ui: &mut Ui, icon: Option<Icon>, text: &str, keys: &str) -> Response { item_on(ui, icon, text, keys, false) }
pub fn item_on(ui: &mut Ui, icon: Option<Icon>, text: &str, keys: &str, on: bool) -> Response {
    let g = ui.painter().layout_no_wrap(text.into(), font(13.0), Color32::PLACEHOLDER);
    let k = (!keys.is_empty()).then(|| ui.painter().layout_no_wrap(keys.into(), font(11.5), DIM));
    let need = g.size().x + if icon.is_some() { 30.0 } else { 12.0 } + k.as_ref().map_or(0.0, |k| k.size().x + 24.0) + 12.0;
    let (r, resp) = ui.allocate_exact_size(vec2(need.max(ui.available_width().min(400.0)), 30.0), Sense::click());
    let hot = resp.hovered() && ui.is_enabled();
    if hot || on { ui.painter().rect_filled(r, 7.0, if hot { HOVER } else { RAISED }); }
    let c = if ui.is_enabled() { TEXT } else { DIM.gamma_multiply(0.6) };
    let mut x = r.left() + 10.0;
    if let Some(i) = icon { i.live(ui.painter(), &resp, pos2(x + 7.0, r.center().y), 16.0, on, c); x += 24.0; }
    ui.painter().galley(pos2(x, r.center().y - g.size().y * 0.5), g, c);
    if let Some(k) = k { ui.painter().galley(pos2(r.right() - 10.0 - k.size().x, r.center().y - k.size().y * 0.5), k, DIM); }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    resp
}

/// One of a few choices, side by side.
pub fn pick<T: PartialEq + Copy>(ui: &mut Ui, now: &mut T, all: &[(T, &str)], width: f32) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
    ui.painter().rect_filled(r, 8.0, RAISED);
    // Equal shares, unless a word needs more than its share: then what is left over is shared out.
    let room = r.width() - 4.0;
    let measure = |z: f32| -> Vec<f32> { all.iter().map(|a| ui.painter().layout_no_wrap(a.1.into(), bold(z), ON).size().x + 9.0).collect() };
    let (mut z, mut need) = (12.0, measure(12.0));
    if need.iter().sum::<f32>() > room { z = 11.0; need = measure(z); }
    let (even, sum) = (room / all.len() as f32, need.iter().sum::<f32>());
    let wide: Vec<f32> = if need.iter().all(|n| *n <= even) { vec![even; all.len()] } else if sum <= room { need.iter().map(|n| n + (room - sum) / all.len() as f32).collect() } else { need.iter().map(|n| n * room / sum).collect() };
    let left = |i: usize| wide[..i].iter().sum::<f32>();
    let mut hit = false;
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let at = all.iter().position(|a| a.0 == *now);
    if let Some(i) = at {
        let x = ui.ctx().animate_value_with_time(id.with("x"), left(i), 0.13);
        let w = ui.ctx().animate_value_with_time(id.with("w"), wide[i], 0.13);
        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(2.0 + x, 2.0), vec2(w, r.height() - 4.0)), 6.5, ON);
    }
    for (i, (v, name)) in all.iter().enumerate() {
        let c = Rect::from_min_size(r.min + vec2(2.0 + left(i), 0.0), vec2(wide[i], r.height()));
        let resp = ui.interact(c, id.with(i), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, Some(i) == at, *name));
        let col = if Some(i) == at { ON_TEXT } else if resp.hovered() { TEXT } else { DIM };
        ui.painter().with_clip_rect(c.intersect(ui.clip_rect())).text(c.center(), Align2::CENTER_CENTER, name, if Some(i) == at { bold(z) } else { font(z) }, col);
        if resp.clicked() && *now != *v { *now = *v; hit = true; }
    }
    hit
}

pub struct Slide<'a> { pub name: &'a str, pub min: f32, pub max: f32, /// Fine steps for small values, coarse ones for large.
    pub curve: bool, pub show: &'a dyn Fn(f32) -> String }
/// A bar to pull. The name and the value stand in it; a double click types a value.
pub fn slide(ui: &mut Ui, v: &mut f32, o: Slide<'_>, width: f32) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click_and_drag());
    let to = |v: f32| -> f32 { let k = ((v - o.min) / (o.max - o.min)).clamp(0.0, 1.0); if o.curve { k.powf(1.0 / 2.6) } else { k } };
    let from = |k: f32| -> f32 { let k = k.clamp(0.0, 1.0); o.min + (o.max - o.min) * if o.curve { k.powf(2.6) } else { k } };
    let edit = resp.id.with("text");
    let typing: Option<String> = ui.data(|d| d.get_temp(edit));
    if let Some(mut s) = typing {
        ui.painter().rect_filled(r, 8.0, RAISED);
        let e = ui.put(r.shrink2(vec2(8.0, 4.0)), egui::TextEdit::singleline(&mut s).frame(egui::Frame::NONE).font(font(13.0)));
        if !e.has_focus() && !e.lost_focus() { e.request_focus(); }
        if e.lost_focus() {
            let n: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == ',').map(|c| if c == ',' { '.' } else { c }).collect();
            if let Ok(x) = n.parse::<f32>() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                // Percentages are typed as they are shown.
                let x = if (o.show)(o.max).ends_with('%') { x / 100.0 } else { x };
                *v = x.clamp(o.min, o.max);
                resp.mark_changed();
            }
            ui.data_mut(|d| d.remove::<String>(edit));
        } else { ui.data_mut(|d| d.insert_temp(edit, s)); }
        return resp;
    }
    if resp.double_clicked() { ui.data_mut(|d| d.insert_temp(edit, String::new())); }
    if (resp.dragged() || resp.clicked()) && !resp.double_clicked() && let Some(p) = resp.interact_pointer_pos() {
        let n = from((p.x - r.left()) / r.width());
        if n != *v { *v = n; resp.mark_changed(); }
    }
    if resp.hovered() {
        let d = ui.input(|i| i.smooth_scroll_delta().y);
        if d != 0.0 { *v = from(to(*v) + d * 0.0012); resp.mark_changed(); }
    }
    let k = to(*v);
    ui.painter().rect_filled(r, 8.0, RAISED);
    let hot = resp.hovered() || resp.dragged();
    let fill = Rect::from_min_max(r.min, pos2(r.left() + r.width() * k, r.bottom()));
    ui.painter().with_clip_rect(fill.intersect(ui.clip_rect())).rect_filled(r, 8.0, if hot { HOVER } else { mix(RAISED, HOVER, 0.75) });
    if k > 0.01 && k < 0.99 { ui.painter().vline(fill.right(), r.shrink(6.0).y_range(), Stroke::new(1.5, if hot { TEXT } else { DIM })); }
    ui.painter().text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, o.name, font(12.0), DIM);
    ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, (o.show)(*v), bold(12.0), TEXT);
    resp.widget_info(|| egui::WidgetInfo::slider(true, *v as f64, o.name));
    resp
}
pub fn percent(v: f32) -> String { format!("{:.0}%", v * 100.0) }

pub fn toggle(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let width = ui.available_width().max(38.0);
    let text_width = (width - 38.0).max(1.0);
    let color = if ui.is_enabled() { TEXT } else { DIM };
    // Translate/wrap before measuring the row; never draw a long label beneath the switch.
    let label = ui.painter().layout(name.into(), font(13.0), color, text_width);
    let (r, mut resp) = ui.allocate_exact_size(vec2(width, (label.size().y + 8.0).max(26.0)), Sense::click());
    if resp.clicked() { *on = !*on; resp.mark_changed(); }
    let k = ease(ui.ctx(), resp.id, *on, 0.18);
    let s = Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), vec2(30.0, 18.0));
    ui.painter().rect_filled(s, 9.0, mix(HOVER, ON, k));
    ui.painter().circle_filled(pos2(s.left() + 9.0 + k * 12.0, s.center().y), 6.5, mix(DIM, ON_TEXT, k));
    let clip = Rect::from_min_max(r.min, pos2(r.left() + text_width, r.bottom())).intersect(ui.clip_rect());
    ui.painter().with_clip_rect(clip).galley(pos2(r.left(), r.center().y - label.size().y * 0.5), label, color);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
    resp
}

pub fn title(ui: &mut Ui, text: &str) { ui.label(egui::RichText::new(text).font(bold(13.0)).color(TEXT)); }
pub fn note(ui: &mut Ui, text: &str) { ui.label(egui::RichText::new(text).font(font(12.0)).color(DIM)); }
pub fn rule(ui: &mut Ui) { let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover()); ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, LINE)); }

/// A floating part of the window.
pub fn card() -> egui::Frame { egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(14)).stroke(Stroke::new(1.0, LINE)).inner_margin(6).shadow(shadow()) }

pub fn popup<R>(from: &Response, width: f32, add: impl FnOnce(&mut Ui) -> R) -> Option<R> { popup_at(from, width, egui::RectAlign::BOTTOM_START, add) }
pub fn popup_at<R>(from: &Response, width: f32, align: egui::RectAlign, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    egui::Popup::from_toggle_button_response(from).align(align).gap(8.0).width(width).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).frame(card().inner_margin(10)).show(|ui| { ui.set_width(width); add(ui) }).map(|r| r.inner)
}

/// A checkerboard, for see-through pictures.
pub fn checks(p: &egui::Painter, r: Rect, size: f32) {
    let (a, b) = (Color32::from_gray(48), Color32::from_gray(60));
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    p.rect_filled(r, 0.0, a);
    let (nx, ny) = ((r.width() / size).ceil() as i32, (r.height() / size).ceil() as i32);
    for y in 0..ny { for x in 0..nx { if (x + y) & 1 == 0 { p.rect_filled(Rect::from_min_size(r.min + vec2(x as f32, y as f32) * size, Vec2::splat(size)), 0.0, b); } } }
}

/// A fixed-width choice list in a separate foreground layer. Never contributes
/// to the layout of its anchor, even when there is not enough space below it.
pub fn choice_popup<T: Copy + PartialEq>(from: &Response, selected: T, choices: &[(T, &str)]) -> Option<T> {
    let ctx = &from.ctx;
    let id = egui::Popup::default_response_id(from);
    if !from.enabled() || !from.interact_rect.is_positive() {
        egui::Popup::close_id(ctx, id);
        return None;
    }
    let was_open = egui::Popup::is_id_open(ctx, id);
    let arrow_open = !was_open && from.has_focus() && ctx.input_mut(|i| {
        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
    });
    if !was_open && !from.clicked() && !arrow_open { return None; }
    if (from.clicked() && !was_open) || arrow_open {
        ctx.data_mut(|d| d.insert_temp(id.with("focus"), true));
    }
    let (align, width, height) = choice_geometry(ctx.content_rect(), from.rect, choices.len());
    let mut popup = egui::Popup::from_toggle_button_response(from)
        .kind(egui::PopupKind::Menu).align(align).align_alternatives(&[]).gap(4.0)
        .width(width).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).frame(card());
    if arrow_open { popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(true))); }
    let escape = was_open && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let response = popup.show(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 1.0;
        let focus = !ui.is_sizing_pass() && ui.data_mut(|d| d.remove_temp::<bool>(id.with("focus"))).unwrap_or(false);
        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            let mut picked = None;
            for &(value, text) in choices {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                let on = value == selected;
                if focus && on { resp.request_focus(); }
                if resp.gained_focus() { resp.scroll_to_me(None); }
                if resp.hovered() || resp.has_focus() || on {
                    ui.painter().rect_filled(r, 7.0, if resp.hovered() || resp.has_focus() { HOVER } else { RAISED });
                }
                let g = ui.painter().layout_no_wrap(text.into(), font(13.0), TEXT);
                ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).galley(pos2(r.left() + 10.0, r.center().y - g.size().y * 0.5), g, TEXT);
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, text));
                if resp.clicked() { picked = Some(value); ui.close(); }
            }
            picked
        }).inner
    });
    if let Some(r) = &response {
        if from.layer_id.order == r.response.layer_id.order { ctx.set_sublayer(from.layer_id, r.response.layer_id); }
    }
    let picked = response.and_then(|r| r.inner);
    if escape || picked.is_some() { from.request_focus(); }
    picked
}

fn choice_geometry(view: Rect, anchor: Rect, count: usize) -> (egui::RectAlign, f32, f32) {
    // Frame: six-point margins plus one-point stroke each side.
    let width = (anchor.width().min(view.width() - 8.0) - 14.0).max(1.0);
    let content = (count as f32 * 31.0 - 1.0).max(0.0);
    let below = (view.bottom() - anchor.bottom() - 20.0).max(0.0);
    let above = (anchor.top() - view.top() - 20.0).max(0.0);
    let down = below >= content || below >= above;
    (if down { egui::RectAlign::BOTTOM_START } else { egui::RectAlign::TOP_START }, width,
        content.min(if down { below } else { above }).max(1.0))
}

#[cfg(test)]
mod choice_tests {
    use super::*;
    #[test]
    fn chooser_open_close_preserves_parent_geometry() {
        let ctx = egui::Context::default();
        super::super::theme::setup(&ctx);
        let surface = Rect::from_min_size(pos2(0.0, 0.0), vec2(850.0, 500.0));
        let frame = |open: Option<bool>| {
            let mut bounds = [Rect::NOTHING; 3];
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(surface), ..Default::default() }, |root| {
                let ctx = root.ctx();
                let area = egui::Area::new(egui::Id::unique("chooser-regression-dialog"))
                    .order(egui::Order::Foreground).fixed_pos(pos2(100.0, 110.0)).fade_in(false)
                    .show(ctx, |ui| {
                        ui.set_width(340.0);
                        let (_, trigger) = ui.allocate_exact_size(vec2(300.0, 28.0), Sense::click());
                        bounds[0] = trigger.rect;
                        let id = egui::Popup::default_response_id(&trigger);
                        match open {
                            Some(true) => egui::Popup::open_id(ctx, id),
                            Some(false) => egui::Popup::close_id(ctx, id),
                            None => {}
                        }
                        choice_popup(&trigger, 0, &[(0, "Codex"), (1, "Claude"), (2, "Cursor"), (3, "Copilot"), (4, "Other")]);
                        let (footer, _) = ui.allocate_exact_size(vec2(300.0, 34.0), Sense::hover());
                        bounds[1] = footer;
                    });
                bounds[2] = area.response.rect;
            });
            out.textures_delta.clear(); // This geometry-only test has no renderer.
            bounds
        };
        frame(None); // native area sizing pass
        let closed = frame(None);
        frame(Some(true)); // native popup sizing pass
        let opened = frame(None);
        assert!(egui::Popup::is_any_open(&ctx));
        assert_eq!(closed, opened, "opening the chooser reflowed its parent");
        let closed_again = frame(Some(false));
        assert_eq!(closed, closed_again, "closing the chooser reflowed its parent");
    }
    #[test]
    fn chooser_flips_and_scrolls_within_viewport() {
        let view = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 500.0));
        let top = Rect::from_min_size(pos2(200.0, 50.0), vec2(300.0, 28.0));
        let bottom = top.translate(vec2(0.0, 380.0));
        assert_eq!(choice_geometry(view, top, 5), (egui::RectAlign::BOTTOM_START, 286.0, 154.0));
        assert_eq!(choice_geometry(view, bottom, 5), (egui::RectAlign::TOP_START, 286.0, 154.0));
        let short = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 200.0));
        let (_, w, h) = choice_geometry(short, top, 20);
        assert!(w + 14.0 <= short.width() && h + 20.0 <= short.height());
    }
}
