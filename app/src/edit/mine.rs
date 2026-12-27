//! Effects somebody put together themselves, kept for the next film.
use super::*;
use crate::ui::icons::*;
use egui::{Color32, Sense, Ui};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Mine { pub id: u64, pub name: String, pub sound: bool, pub fx: Vec<Fx> }
pub fn load() -> Vec<Mine> { store::load("effects.json") }
impl Editor {
    fn keep_mine(&self) { store::keep("effects.json", &self.mine); }
    pub fn keep_look(&mut self, c: &Clip) {
        let l = if c.is_sound() { &c.tone.fx } else { &c.fx };
        if l.is_empty() { return; }
        let name = l.iter().take(3).filter_map(|f| fx::effect(&f.kind).or(fx::sound_effect(&f.kind))).map(|d| tr(d.name)).collect::<Vec<_>>().join(" + ");
        let id = self.mine.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        self.mine.insert(0, Mine { id, name, sound: c.is_sound(), fx: l.clone() });
        self.keep_mine();
        self.say(tr("Kept. It is on the Effects shelf now."), false);
        self.tab = Some(Tab::Effects);
    }
    pub fn add_mine(&mut self, id: u64) {
        let Some(m) = self.mine.iter().find(|m| m.id == id).cloned() else { return };
        let ids = self.meant(m.sound);
        if ids.is_empty() { self.say(tr("Choose a clip first"), false); return; }
        self.change(tr("Effect"), None, |p| for i in &ids { for f in &m.fx { let n = p.id(); if let Some(c) = p.clip_mut(*i) { let f = Fx { id: n, ..f.clone() }; if m.sound { c.tone.fx.push(f) } else { c.fx.push(f) } } } });
        self.focus_fx = true;
        if self.sel.is_empty() { self.sel = ids; }
    }
}
/// The group at the top of the effects.
pub fn show(ui: &mut Ui, ed: &mut Editor, sound: bool, n: usize, w: f32) {
    let list: Vec<Mine> = ed.mine.iter().filter(|m| m.sound == sound).cloned().collect();
    if list.is_empty() { return; }
    ui.add_space(6.0);
    title(ui, tr("Mine"));
    let rename = Eid::unique("mine-name");
    let naming: Option<(u64, String)> = ui.data(|d| d.get_temp(rename));
    let mut gone = None;
    for row in list.chunks(if sound { 1 } else { n }) { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; for m in row {
        let resp = if sound {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, 36.0), Sense::click_and_drag());
            let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
            ui.painter().rect_filled(r, 8.0, RAISED.gamma_multiply(0.5 + 0.5 * h));
            STAR.live(ui.painter(), &resp, pos2(r.left() + 20.0, r.center().y), 16.0, false, WORDS);
            ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, library::shorten(ui, &m.name, r.width() - 50.0, 13.0), font(13.0), TEXT);
            library::start(ed, &resp, library::Carry { thing: library::Thing::Mine(m.id), name: m.name.clone(), tex: None, icon: STAR, color: WORDS });
            resp
        } else {
            let t = library::tile(ui, w, &m.name, (w * 9.0 / 16.0).round());
            let hot = library::hover_time(ui, &t.resp);
            let tex = ed.tiles.show(&ed.st, &mut ed.comp, ui.ctx(), &format!("mine {} {}", m.id, m.fx.len()), hot, 0.62, |p| { let i = tiles::sea(p, 0, 3600 * SEC); if let Some(c) = p.clip_mut(i) { c.fx = m.fx.clone(); } });
            library::frame(ui, &t, tex, None);
            library::start(ed, &t.resp, library::Carry { thing: library::Thing::Mine(m.id), name: m.name.clone(), tex: tex.map(|t| (t, library::full())), icon: STAR, color: WORDS });
            t.resp
        };
        if resp.clicked() { ed.add_mine(m.id); }
        egui::Popup::context_menu(&resp).frame(card().inner_margin(8)).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(210.0);
            let mut s = naming.clone().filter(|x| x.0 == m.id).map_or(m.name.clone(), |x| x.1);
            let e = egui::Frame::new().fill(RAISED).corner_radius(8).inner_margin(7).show(ui, |ui| ui.add(egui::TextEdit::singleline(&mut s).frame(egui::Frame::NONE).font(font(13.0)).desired_width(190.0))).inner;
            if e.changed() { ui.data_mut(|d| d.insert_temp(rename, (m.id, s.clone()))); if let Some(x) = ed.mine.iter_mut().find(|x| x.id == m.id) && !s.trim().is_empty() { x.name = s.trim().into(); } ed.keep_mine(); }
            if e.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) { ui.data_mut(|d| d.remove::<(u64, String)>(rename)); ui.close(); }
            if item(ui, Some(TRASH), tr("Delete"), "").clicked() { gone = Some(m.id); ui.close(); }
        });
    } }); }
    let _ = Color32::WHITE;
    if let Some(g) = gone { ed.mine.retain(|m| m.id != g); ed.keep_mine(); }
}
