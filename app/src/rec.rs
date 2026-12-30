//! The recorder: a small window that runs by itself, so that nothing of the editor is loaded while a game is played.
use crate::{brand, desk, door, edit::{bar::window_button, library::shorten}, hot, i18n::{self, tr}, settings::Settings, shell::{self, Face, Stage, Win}, ui::{icons::*, motion, theme::*, widgets::*}};
use egui::{Align2, Color32, Id as Eid, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use outtake_engine::{store, strips};
use outtake_record::{Do, Done, Order, Place, Recorder, Source, State, asks, places};
use outtake_sound::device::{self, Device};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::mpsc, time::{Duration, Instant}};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish {
    /// The desktop's word for what was picked last time.
    token: Option<String>, /// The name of the screen or window, where the app lists them itself.
    place: String, fps: i32, high: u32, look: u8, game: bool, talk: bool, mic: bool, mic_id: String, cam: bool, cam_id: String, again: u32, keep: bool, keys: bool, hide: bool, folder: Option<PathBuf>,
}
impl Default for Wish { fn default() -> Self { Wish { token: None, place: String::new(), fps: 60, high: 0, look: 21, game: true, talk: true, mic: true, mic_id: String::new(), cam: false, cam_id: String::new(), again: 30, keep: false, keys: false, hide: true, folder: None } } }

enum News { Said(String), Hot(&'static str), Folder(Vec<PathBuf>), Lists(Vec<Place>, Vec<Device>, Vec<(String, String)>), Keys(bool) }
struct Rec {
    st: Stage, set: Settings, wish: Wish, saved: Wish, run: Option<(Recorder, Wish)>, state: State, asked: bool, /// Record as soon as there is a picture.
    go: bool, error: Option<String>, word: Option<(String, Instant)>, last: Option<(Done, u64, f64)>, tx: mpsc::Sender<News>, rx: mpsc::Receiver<News>, places: Vec<Place>, mics: Vec<Device>, cams: Vec<(String, String)>, listed: Instant,
    face: Option<egui::TextureHandle>, eye: Option<egui::TextureHandle>, looked: Instant, front: bool, down: bool, quit: bool, hot: Option<outtake_record::Running>, kept: bool, keys_on: bool, more: bool, blip: Option<device::Running>, awake: bool, size: egui::Vec2,
}
const W: f32 = 400.0;
const TALL: f32 = 664.0;
const LOW: f32 = 408.0;

pub fn run(go: bool) {
    let look = shell::Look { title: format!("{} {}", brand::NAME, tr("Recorder")), size: [W, TALL], min: [W, 320.0], fixed: true, top: false, maximized: false, cover: None };
    let r = shell::run(look, move |st| Box::new(Rec::new(st, go)));
    if let Err(e) = r { eprintln!("{}: {e}", brand::NAME); std::process::exit(1); }
}
fn folder(w: &Wish) -> PathBuf { w.folder.clone().unwrap_or_else(|| store::videos().join(brand::NAME)) }
impl Rec {
    fn new(st: Stage, go: bool) -> Rec {
        let set = Settings::load();
        i18n::set(set.lang);
        motion::set_calm(set.calm);
        let wish: Wish = store::load("recorder.json");
        let (tx, rx) = mpsc::channel();
        let (t, w) = (tx.clone(), st.wake.clone());
        let _ = door::open("recorder", move |s| { let _ = t.send(News::Said(s)); w(); });
        let (t, w) = (tx.clone(), st.wake.clone());
        let w3 = st.wake.clone();
        outtake_core::diary::wake(move || w3());
        let hot = hot::listen(move |k| { let _ = t.send(News::Hot(k)); w(); });
        let mut r = Rec { st, set, saved: wish.clone(), wish, run: None, state: State::default(), asked: false, go, error: None, word: None, last: None, tx, rx, places: vec![], mics: vec![], cams: vec![], listed: Instant::now(), face: None, eye: None, looked: Instant::now(), front: false, down: false, quit: false, hot, kept: false, keys_on: false, more: false, blip: None, awake: true, size: vec2(W, TALL) };
        r.lists();
        let (t, w) = (r.tx.clone(), r.st.wake.clone());
        std::thread::spawn(move || { if hot::kept() { let _ = t.send(News::Keys(hot::on())); w(); } });
        // Where the desktop asks, it is only asked when somebody wants something, or it remembers.
        if !asks() || r.wish.token.is_some() || go { r.open(); }
        r
    }
    fn lists(&mut self) {
        self.listed = Instant::now();
        let (t, w) = (self.tx.clone(), self.st.wake.clone());
        std::thread::spawn(move || { let _ = t.send(News::Lists(places(), device::list(true), outtake_record::cam::list())); w(); });
    }
    fn source(&self) -> Source {
        if let Ok(s) = std::env::var("OUTTAKE_SOURCE") { if s == "test" { return Source::Test(1920, 1080); } if let Some(n) = s.strip_prefix("node:").and_then(|n| n.parse().ok()) { return Source::Node(n); } }
        if asks() { return Source::Ask(self.wish.token.clone()); }
        let l = if self.places.is_empty() { places() } else { self.places.clone() };
        l.iter().find(|p| p.name == self.wish.place).or(l.first()).map_or(Source::Screen(0), |p| p.source.clone())
    }
    fn open(&mut self) {
        self.run = None;
        self.face = None;
        self.error = None;
        self.asked = asks() && self.wish.token.is_none();
        let w = &self.wish;
        let o = Order { source: self.source(), crop: None, fps: w.fps, high: (w.high > 0).then_some(w.high), look: w.look, game: w.game, talk: w.talk, mic: w.mic.then(|| w.mic_id.clone()), cam: w.cam.then(|| w.cam_id.clone()), again: if w.keep { w.again } else { 0 }, keys: w.keys, folder: folder(w), ..Default::default() };
        let wake = self.st.wake.clone();
        self.run = Some((Recorder::open(o, move || wake()), self.wish.clone()));
    }
    /// Something was set differently: the recorder starts anew with it, unless it is at work.
    fn fresh(&mut self) { if self.run.is_some() && !self.state.on { self.open(); } }
    fn act(&mut self, what: &str) {
        match what {
            "toggle" => {
                if self.state.on { self.tell(Do::End); }
                else if self.state.finalizing { self.say(tr("Finishing the recording…")); }
                else if self.state.ready { self.last = None; self.tell(Do::Begin); if self.wish.hide { self.down = true; } }
                else { self.go = true; if self.run.is_none() || self.error.is_some() { self.open(); } }
            }
            "again" => if self.state.ready && self.wish.keep { self.tell(Do::Again); } else { self.say(tr("Switch on “Keep the last moments” first")); },
            "mark" => { self.tell(Do::Mark); if self.state.on { self.sound("tick"); } }
            "pause" => self.tell(Do::Pause),
            "still" => crate::still::open(0),
            // From the button: this window steps out of the picture first.
            "still-here" => { self.down = true; crate::still::open(500); }
            _ => self.front = true,
        }
    }
    fn tell(&self, d: Do) { if let Some((r, _)) = &self.run { r.tell(d); } }
    fn say(&mut self, s: &str) { self.word = Some((s.into(), Instant::now())); }
    /// A little sound says that it worked, for people who look at their game. It isn't recorded.
    fn sound(&mut self, id: &str) {
        let Some(x) = outtake_sound::made::make(id) else { return };
        let mut at = 0;
        self.blip = device::play(&self.set.speaker, Box::new(move |b| { b.fill(0.0); let n = b.len().min(x.len().saturating_sub(at)); for (o, s) in b.iter_mut().zip(&x[at.min(x.len())..]) { *o = s * 0.35; } at += n; }), Box::new(|_| {})).ok();
    }
    fn news(&mut self) {
        while let Ok(n) = self.rx.try_recv() {
            match n {
                News::Said(s) => self.act(&s),
                News::Hot(k) => self.act(k),
                News::Folder(v) => if let Some(d) = v.into_iter().next() { self.wish.folder = Some(d); self.fresh(); },
                News::Lists(p, m, c) => { let first = self.places.is_empty(); (self.places, self.mics, self.cams) = (p, m, c); let _ = first; }
                News::Keys(on) => (self.kept, self.keys_on) = (true, on),
            }
        }
        let Some((r, _)) = &self.run else { self.state = State::default(); return };
        let was = self.state.on;
        self.state = r.state();
        if let Some(t) = r.take_token() && self.wish.token.as_ref() != Some(&t) { self.wish.token = Some(t.clone()); if let Some(x) = &mut self.run { x.1.token = Some(t); } }
        let Some((r, _)) = &self.run else { return };
        let (mut done, word) = (r.take_done(), r.take_word());
        if let Some(w) = word { self.say(tr(w)); }
        if let Some(e) = self.state.error.clone() {
            self.go = false;
            outtake_core::diary::line(&format!("the recorder says: {e}"));
            // A take that was running is finished first, so that it can be used.
            if was && let Some((r, _)) = self.run.take() { done.extend(r.close()); }
            // A closed question is no trouble. A window that was picked last time may be gone: then the desktop asks again.
            if e == "no" { self.run = None; self.asked = false; } else { self.error = Some(if store::full(&e) { "The disk is full. What was recorded until then is saved.".into() } else { e }); if !was { self.wish.token = None; } self.run = None; self.front = true; }
            self.state = State::default();
        }
        for d in done {
            for (i, w) in d.waves.iter().enumerate() { strips::keep_outline(&d.path, i + 1, w); }
            let size = std::fs::metadata(&d.path).map_or(0, |m| m.len());
            let long = outtake_ff::probe(&d.path).map_or(0, |p| if p.long > 0 { p.long } else { outtake_ff::measure(&d.path) }) as f64 / 1e6;
            if d.moment { self.sound("pop"); } else { self.front = true; }
            self.last = Some((d, size, long));
        }
        if self.state.ready && self.go { self.go = false; self.last = None; self.tell(Do::Begin); if self.wish.hide { self.down = true; } }
    }
    fn look(&mut self, ctx: &egui::Context) {
        let Some((r, _)) = &self.run else { return };
        // Seldom while it records: the game comes first.
        let gap = if self.state.on { 500 } else { 100 };
        if !self.awake || self.looked.elapsed().as_millis() < gap { return; }
        self.looked = Instant::now();
        let mut put = |t: &mut Option<egui::TextureHandle>, name: &str, x: Option<(usize, usize, Vec<u8>)>| if let Some((w, h, d)) = x { let i = egui::ColorImage::from_rgba_unmultiplied([w, h], &d); match t { Some(t) if t.size() == [w, h] => t.set(i, egui::TextureOptions::LINEAR), _ => *t = Some(ctx.load_texture(name, i, egui::TextureOptions::LINEAR)) } };
        put(&mut self.face, "look", r.look().and_then(|s| s.raw.small(560, 315)));
        let cam = self.state.cam.as_ref().and_then(|c| c.lock().unwrap().clone());
        if cam.is_none() { self.eye = None; }
        put(&mut self.eye, "camera", cam.and_then(|c| c.small(200, 150)));
    }

    // ---- the window ----

    fn body(&mut self, ui: &mut Ui, win: &mut Win) {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 12.0, PANEL);
        // The bar on top.
        let top = Rect::from_min_size(full.min, vec2(full.width(), 42.0));
        let drag = ui.interact(top, Eid::unique("top"), Sense::drag());
        if drag.drag_started() { win.drag = true; }
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("top").max_rect(top.shrink2(vec2(10.0, 6.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        u.spacing_mut().item_spacing.x = 2.0;
        if window_button(&mut u, X, tr("Close"), true).clicked() { win.close = true; }
        if window_button(&mut u, MINUS, tr("Minimize"), false).clicked() { win.min = true; }
        if !self.state.on { let r = window_button(&mut u, DOTS, tr("Menu"), false); self.menu(&r); }
        RECORD.paint(ui.painter(), pos2(top.left() + 24.0, top.center().y), 17.0, true, REC);
        ui.painter().text(pos2(top.left() + 41.0, top.center().y), Align2::LEFT_CENTER, tr("Recorder"), bold(13.5), TEXT);

        let k = motion::ease(ui.ctx(), Eid::unique("on"), self.state.on, 0.3);
        // What is recorded, as it looks now.
        let pic = Rect::from_min_size(full.min + vec2(14.0, 46.0), vec2(W - 28.0, (W - 28.0) * 9.0 / 16.0));
        self.screen(ui, pic, k);
        let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - 92.0), full.max);
        let mid = Rect::from_min_max(pos2(full.left() + 14.0, pic.bottom() + 10.0), pos2(full.right() - 14.0, foot.top() - 4.0));
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("mid").max_rect(mid));
        u.spacing_mut().item_spacing = vec2(6.0, 4.0);
        if k > 0.5 { u.set_opacity((k * 2.0 - 1.0).clamp(0.0, 1.0)); self.working(&mut u); } else { u.set_opacity((1.0 - k * 2.0).clamp(0.0, 1.0)); self.options(&mut u); }
        ui.painter().hline(full.x_range().shrink(1.0), foot.top(), Stroke::new(1.0, LINE));
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("foot").max_rect(foot.shrink2(vec2(14.0, 10.0))));
        self.foot(&mut u, k);
        self.words(ui, foot);
        ui.painter().rect_stroke(full.shrink(0.5), 12.0, Stroke::new(1.0, HOVER), StrokeKind::Inside);
    }
    fn screen(&mut self, ui: &mut Ui, r: Rect, k: f32) {
        ui.painter().rect_filled(r, 12.0, STAGE);
        let resp = ui.interact(r, Eid::unique("screen"), Sense::click());
        let h = motion::ease(ui.ctx(), resp.id, resp.hovered() && !self.state.on, 0.15);
        match &self.face {
            Some(t) => {
                let s = t.size_vec2();
                let z = (r.width() / s.x).min(r.height() / s.y);
                let i = Rect::from_center_size(r.center(), s * z);
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().add(egui::epaint::RectShape::filled(i, if i.height() > r.height() - 2.0 && i.width() > r.width() - 2.0 { 12.0 } else { 4.0 }, Color32::WHITE).with_texture(t.id(), whole));
                if let Some(c) = &self.eye { let q = Rect::from_min_size(r.max - vec2(100.0, 78.0), vec2(90.0, 68.0)); ui.painter().add(egui::epaint::RectShape::filled(q, 9.0, Color32::WHITE).with_texture(c.id(), whole)); ui.painter().rect_stroke(q, 9.0, Stroke::new(1.5, Color32::from_white_alpha(60)), StrokeKind::Inside); }
                let size = format!("{} × {}  ·  {} fps", self.state.size.0, self.state.size.1, self.wish.fps);
                chip(ui, r.min + vec2(9.0, 9.0), &size, TEXT);
                if h > 0.0 && asks() { ui.painter().rect_filled(r, 12.0, Color32::from_black_alpha((130.0 * h) as u8)); ui.painter().text(r.center(), Align2::CENTER_CENTER, tr("Choose something else…"), bold(13.5), TEXT.gamma_multiply(h)); }
            }
            None => {
                let c = r.center();
                let (icon, a, b) = if let Some(e) = &self.error { (WARNING, tr("That didn't work"), e.as_str()) } else if self.run.is_some() && self.asked { (MONITOR, tr("Your desktop is asking"), tr("Pick a screen or a window there, then press Share")) } else if self.run.is_some() { (MONITOR, tr("One moment…"), "") } else { (MONITOR, tr("Choose what to record"), tr("A screen or one window. Your desktop will ask.")) };
                icon.live(ui.painter(), &resp, c - vec2(0.0, 32.0), 32.0, false, if self.error.is_some() { WARN } else { DIM.lerp_to_gamma(TEXT, h) });
                ui.painter().text(c + vec2(0.0, 6.0), Align2::CENTER_CENTER, a, bold(14.0), TEXT);
                let mut j = egui::text::LayoutJob::simple(tr_any(b), font(12.0), DIM, r.width() - 50.0);
                j.halign = egui::Align::Center;
                let g = ui.painter().layout_job(j);
                ui.painter().galley(c + vec2(0.0, 22.0), g, DIM);
            }
        }
        ui.painter().rect_stroke(r, 12.0, Stroke::new(1.0 + k, LINE.lerp_to_gamma(REC, k)), StrokeKind::Inside);
        if resp.clicked() && !self.state.on { if asks() { self.wish.token = None; self.open(); } else if self.run.is_none() { self.open(); } }
    }
    fn options(&mut self, ui: &mut Ui) {
        let was = self.wish.clone();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(W - 28.0);
            if !asks() && !self.places.is_empty() {
                let l = self.places.clone();
                let screens = l.iter().filter(|p| matches!(p.source, Source::Screen(_))).count();
                let name = |p: &Place| if matches!(p.source, Source::Screen(_)) { if screens > 1 || p.name.is_empty() { format!("{} {}", tr("Screen"), p.name) } else { tr("The whole screen").into() } } else { p.name.clone() };
                let now = l.iter().find(|p| p.name == self.wish.place).or(l.first()).map_or(String::new(), name);
                let r = row(ui, MONITOR, &now, None, None, true);
                popup(&r, W - 60.0, |ui| egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| { ui.spacing_mut().item_spacing.y = 1.0; for p in &l { let n = shorten(ui, &name(p), W - 130.0, 13.0); if item_on(ui, Some(if matches!(p.source, Source::Screen(_)) { MONITOR } else { WINDOW }), &n, "", p.name == self.wish.place).clicked() { self.wish.place = p.name.clone(); ui.close(); } } }));
            }
            let level = |n: &str| self.state.levels.iter().find(|l| l.0 == n).map_or(0.0, |l| l.1);
            row(ui, GAME, tr("Game and everything else"), Some(level("Game")), Some(&mut self.wish.game), false);
            row(ui, HEADPHONES, tr("Discord and other calls"), Some(level("Voices")), Some(&mut self.wish.talk), false);
            let mic = self.mics.iter().find(|d| d.id == self.wish.mic_id).map_or(tr("Microphone").to_string(), |d| d.name.clone());
            let r = row(ui, MIC, &mic, Some(level("Mic")), Some(&mut self.wish.mic), true);
            popup(&r, W - 60.0, |ui| { ui.spacing_mut().item_spacing.y = 1.0; if item_on(ui, None, tr("As the computer has it"), "", self.wish.mic_id.is_empty()).clicked() { self.wish.mic_id.clear(); ui.close(); } for d in &self.mics { let n = shorten(ui, &d.name, W - 100.0, 13.0); if item_on(ui, None, &n, "", d.id == self.wish.mic_id).clicked() { self.wish.mic_id = d.id.clone(); self.wish.mic = true; ui.close(); } } });
            let none = self.cams.is_empty();
            let cam = if none { tr("No camera connected").to_string() } else { self.cams.iter().find(|c| c.0 == self.wish.cam_id).or(self.cams.first()).map_or(String::new(), |c| c.1.clone()) };
            let r = ui.add_enabled_ui(!none, |ui| row(ui, WEBCAM, &cam, None, Some(&mut self.wish.cam), self.cams.len() > 1)).inner;
            if self.cams.len() > 1 { popup(&r, W - 60.0, |ui| for c in &self.cams { if item_on(ui, None, &c.1, "", c.0 == self.wish.cam_id).clicked() { self.wish.cam_id = c.0.clone(); self.wish.cam = true; ui.close(); } }); }
            ui.add_space(4.0);
            let mut s = self.wish.keep;
            if row(ui, RECENT, tr("Keep the last moments"), None, Some(&mut s), false).changed() || s != self.wish.keep { self.wish.keep = s; }
            if self.wish.keep {
                pick(ui, &mut self.wish.again, &[(15, "15 s"), (30, "30 s"), (60, "1 min"), (180, "3 min")], W - 28.0);
                let mb = self.state.kept_bytes as f64 / 1048576.0;
                note(ui, &if self.state.kept > 0.5 { format!("{} {:.0} s, {:.0} MB. {}", tr("In memory now:"), self.state.kept, mb, tr("Something great happened? Save it afterwards.")) } else { tr("Something great happened? Save it afterwards.").into() });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| { pick(ui, &mut self.wish.high, &[(0, tr("Full")), (1440, "1440"), (1080, "1080"), (720, "720")], 212.0); pick(ui, &mut self.wish.fps, &[(30, "30 fps"), (60, "60 fps")], W - 28.0 - 218.0); });
        });
        if was != self.wish { self.fresh(); }
    }
    fn menu(&mut self, r: &egui::Response) {
        popup(r, 300.0, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let was = self.wish.clone();
            title(ui, tr("Shortcuts inside games"));
            for (k, a) in hot::keys().iter().zip(hot::ALL) { ui.horizontal(|ui| { note(ui, tr(a.1)); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(*k).font(bold(12.0)).color(TEXT))); }); }
            if self.kept { let mut on = self.keys_on; if toggle(ui, &mut on, tr("Enter them in the desktop's settings")).changed() { if hot::set(on) { self.keys_on = on; } } note(ui, tr("They then stand under Settings, Keyboard, Custom Shortcuts, where you can change them.")); }
            else { note(ui, if self.hot.is_some() { tr("They work while this window is open.") } else { tr("This desktop doesn't let apps listen for keys. In its keyboard settings, add the command: outtake signal toggle") }); }
            rule(ui);
            toggle(ui, &mut self.wish.hide, tr("Step aside while recording"));
            toggle(ui, &mut self.wish.keys, tr("Note which keys I press"));
            note(ui, tr("For showing them in the video. Leave it off while you type passwords."));
            #[cfg(target_os = "linux")]
            if self.wish.keys && asks() && !outtake_record::linux::keys::can() { note(ui, tr("On Wayland only games that use X11 can be seen this way.")); }
            rule(ui);
            title(ui, tr("How good it looks"));
            pick(ui, &mut self.wish.look, &[(25, tr("Smaller files")), (21, tr("Good")), (16, tr("Best"))], 288.0);
            rule(ui);
            let f = folder(&self.wish);
            if item(ui, Some(FOLDER), tr("Change the folder…"), "").on_hover_text(f.display().to_string()).clicked() { ui.close(); let (t, w) = (self.tx.clone(), self.st.wake.clone()); std::thread::spawn(move || { let v = desk::choose(&desk::Ask { title: tr("Where recordings go").into(), kinds: vec![], save: false, many: false, folder: true, name: String::new(), dir: Some(f) }); let _ = t.send(News::Folder(v)); w(); }); }
            let f = folder(&self.wish);
            if item(ui, Some(FORWARD), tr("Show the folder"), "").clicked() { ui.close(); let _ = std::fs::create_dir_all(&f); desk::open(&f); }
            if item(ui, Some(CLAPPERBOARD), tr("Open the editor"), "").clicked() { ui.close(); editor(None); }
            if was != self.wish { self.fresh(); }
        });
    }
    /// While it records there is little to see: whether every sound is there, and how long it runs.
    fn working(&mut self, ui: &mut Ui) {
        for (n, l) in self.state.levels.clone() { let (i, t) = match n.as_str() { "Game" => (GAME, tr("Game and everything else")), "Voices" => (HEADPHONES, tr("Discord and other calls")), _ => (MIC, tr("Microphone")) }; row(ui, i, t, Some(l), None, false); }
        let g = |b: u64| if b > 1 << 30 { format!("{:.1} GB", b as f64 / (1u64 << 30) as f64) } else { format!("{:.0} MB", b as f64 / 1048576.0) };
        let mut s = g(self.state.bytes);
        if self.state.marks > 0 { s += &format!("  ·  {} {}", self.state.marks, tr("marks")); }
        if let Some(r) = self.state.room { s += &format!("  ·  {} {}", g(r), tr("free")); }
        ui.add_space(2.0);
        note(ui, &s);
        if self.state.missed > self.wish.fps as u64 { note(ui, tr("Your computer can't quite keep up. Choose a smaller size or 30 fps next time.")); }
    }
    fn foot(&mut self, ui: &mut Ui, k: f32) {
        let r = ui.max_rect();
        let on = self.state.on;
        // The button in the middle turns from a dot into a square.
        let c = pos2(r.left() + 36.0, r.center().y);
        let b = Rect::from_center_size(c, Vec2::splat(64.0));
        let resp = ui.interact(b, Eid::unique("go"), Sense::click()).on_hover_text(hot::keys()[0]);
        let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.14);
        let can = !self.go;
        ui.painter().circle_stroke(c, 29.0, Stroke::new(3.0, ON.gamma_multiply(if can { 0.9 } else { 0.35 })));
        let half = 22.0 + 1.5 * h - 10.0 * k;
        ui.painter().rect_filled(Rect::from_center_size(c, Vec2::splat(half * 2.0)), half * (1.0 - k) + 4.0 * k, REC.lerp_to_gamma(Color32::WHITE, h * 0.12));
        if self.go { let t = ui.input(|i| i.time) as f32; let a = t * 5.0; let p: Vec<_> = (0..=14).map(|i| { let x = a + i as f32 * 0.13; c + vec2(x.cos(), x.sin()) * 29.0 }).collect(); ui.painter().add(egui::Shape::line(p, Stroke::new(3.0, REC))); ui.ctx().request_repaint(); }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, if on { tr("Stop") } else { tr("Record") }));
        if resp.clicked() { self.act("toggle"); }
        let x = r.left() + 82.0;
        if on {
            let s = self.state.secs as u64;
            let t = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) };
            ui.painter().text(pos2(x, c.y - 9.0), Align2::LEFT_CENTER, t, bold(26.0), TEXT);
            ui.painter().text(pos2(x, c.y + 16.0), Align2::LEFT_CENTER, if self.state.paused { tr("Paused") } else { tr("Recording") }, font(12.0), if self.state.paused { WARN } else { REC });
            let mut u = ui.new_child(egui::UiBuilder::new().id_salt("acts").max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)));
            u.spacing_mut().item_spacing.x = 6.0;
            if tool(&mut u, MARK, false, 40.0, &format!("{}  {}", tr("Set a mark"), hot::keys()[2])).clicked() { self.act("mark"); }
            if tool(&mut u, if self.state.paused { PLAY } else { PAUSE }, self.state.paused, 40.0, if self.state.paused { tr("Go on") } else { tr("Pause") }).clicked() { self.act("pause"); }
            if self.wish.keep && tool(&mut u, RECENT, false, 40.0, &format!("{}  {}", tr("Save the last moments"), hot::keys()[1])).clicked() { self.act("again"); }
            return;
        }
        if let Some((d, size, long)) = self.last.clone() {
            let k = motion::enter(ui.ctx(), Eid::unique(("last", &d.path)), 0.0, 0.35);
            ui.set_opacity(k);
            let s = long as u64;
            CHECK.paint(ui.painter(), pos2(x + 7.0, c.y - 11.0), 15.0, false, GOOD);
            ui.painter().text(pos2(x + 20.0, c.y - 11.0), Align2::LEFT_CENTER, if d.moment { tr("Moment saved") } else { tr("Saved") }, bold(14.0), TEXT);
            ui.painter().text(pos2(x, c.y + 11.0), Align2::LEFT_CENTER, format!("{}:{:02}  ·  {:.0} MB", s / 60, s % 60, (size as f64 / 1048576.0).max(1.0)), font(12.0), DIM);
            let mut u = ui.new_child(egui::UiBuilder::new().id_salt("acts").max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)));
            u.spacing_mut().item_spacing.x = 6.0;
            if button(&mut u, Some(SCISSORS), tr("Edit"), true).clicked() { editor(Some(&d.path)); }
            if tool(&mut u, FOLDER, false, 36.0, tr("Show the folder")).clicked() { desk::reveal(&d.path); }
            return;
        }
        ui.painter().text(pos2(x, c.y - 10.0), Align2::LEFT_CENTER, tr("Record"), bold(16.0), TEXT);
        let s = if self.kept && !self.keys_on || self.hot.is_none() && !self.kept { tr("Or set shortcuts in the menu above").to_string() } else { format!("{} {}", hot::keys()[0], tr("also works inside games")) };
        let s = shorten(ui, &s, r.right() - x - if self.wish.keep { 96.0 } else { 50.0 }, 12.0);
        ui.painter().text(pos2(x, c.y + 11.0), Align2::LEFT_CENTER, s, font(12.0), DIM);
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("acts").max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)));
        u.spacing_mut().item_spacing.x = 6.0;
        if tool(&mut u, CAMERA, false, 40.0, &format!("{}  {}", tr("Take a picture"), hot::keys()[3])).clicked() { self.act("still-here"); }
        if self.wish.keep { if tool(&mut u, RECENT, false, 40.0, &format!("{}  {}", tr("Save the last moments"), hot::keys()[1])).clicked() { self.act("again"); } }
    }
    fn words(&mut self, ui: &mut Ui, foot: Rect) {
        let Some((s, t)) = &self.word else { return };
        let age = t.elapsed().as_secs_f32();
        if age > 5.0 { self.word = None; return; }
        let k = (age * 6.0).min(1.0).min((5.0 - age) * 4.0);
        let g = ui.painter().layout(s.clone(), font(12.5), TEXT, W - 70.0);
        let b = Rect::from_center_size(pos2(foot.center().x, foot.top() - 16.0 - g.size().y * 0.5), g.size() + vec2(24.0, 14.0));
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Eid::unique("word")));
        p.rect_filled(b, 10.0, HOVER.gamma_multiply(k));
        p.galley(b.min + vec2(12.0, 7.0), g, TEXT.gamma_multiply(k));
        ui.ctx().request_repaint_after(Duration::from_millis(60));
    }
}
fn tr_any(s: &str) -> String { i18n::find(s).to_string() }
fn chip(ui: &Ui, at: egui::Pos2, s: &str, c: Color32) { let g = ui.painter().layout_no_wrap(s.into(), bold(11.0), c); let b = Rect::from_min_size(at, g.size() + vec2(14.0, 8.0)); ui.painter().rect_filled(b, 7.0, Color32::from_black_alpha(165)); ui.painter().galley(b.min + vec2(7.0, 4.0), g, c); }
/// One thing to record: its picture, its name, how loud it is, whether it is wanted.
fn row(ui: &mut Ui, icon: Icon, name: &str, level: Option<f32>, on: Option<&mut bool>, list: bool) -> egui::Response {
    let w = W - 28.0;
    let (r, mut resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
    let h = motion::ease(ui.ctx(), resp.id, resp.hovered() && ui.is_enabled() && (list || on.is_some()), 0.12);
    ui.painter().rect_filled(r, 10.0, RAISED.gamma_multiply(0.6).lerp_to_gamma(HOVER, h * 0.6));
    let lit = on.as_ref().is_none_or(|o| **o);
    icon.live(ui.painter(), &resp, pos2(r.left() + 21.0, r.center().y), 17.0, false, if lit { TEXT } else { FAINT });
    let right = r.right() - if on.is_some() { 52.0 } else { 14.0 };
    let bars = if level.is_some() { 84.0 } else { 0.0 };
    let s = shorten(ui, name, right - bars - r.left() - 46.0 - if list { 18.0 } else { 0.0 }, 13.0);
    let g = ui.painter().layout_no_wrap(s, font(13.0), if lit { TEXT } else { DIM });
    let end = r.left() + 42.0 + g.size().x;
    ui.painter().galley(pos2(r.left() + 42.0, r.center().y - g.size().y * 0.5), g, TEXT);
    if list { DOWN.paint(ui.painter(), pos2(end + 11.0, r.center().y + 1.0), 11.0, false, DIM); }
    if let Some(v) = level {
        // Loudness as the ear takes it: 60 decibels from left to right.
        let v = if lit { (1.0 + 20.0 * v.max(1e-6).log10() / 60.0).clamp(0.0, 1.0) } else { 0.0 };
        for i in 0..14 { let x = right - bars + 4.0 + i as f32 * 5.4; let k = i as f32 / 14.0; let c = if k > 0.92 { REC } else if k > 0.78 { WARN } else { GOOD }; ui.painter().rect_filled(Rect::from_min_size(pos2(x, r.center().y - 5.0), vec2(3.4, 10.0)), 1.5, if v > k { c } else { HOVER.gamma_multiply(0.7) }); }
    }
    if let Some(o) = on {
        let q = Rect::from_center_size(pos2(r.right() - 27.0, r.center().y), vec2(44.0, 34.0));
        let t = ui.interact(q, resp.id.with("switch"), Sense::click());
        if t.clicked() || resp.clicked() && !list { *o = !*o; resp.mark_changed(); }
        let k = motion::ease(ui.ctx(), resp.id.with("k"), *o, 0.18);
        let s = Rect::from_center_size(q.center(), vec2(30.0, 18.0));
        ui.painter().rect_filled(s, 9.0, HOVER.lerp_to_gamma(ON, k));
        ui.painter().circle_filled(pos2(s.left() + 9.0 + k * 12.0, s.center().y), 6.5, DIM.lerp_to_gamma(ON_TEXT, k));
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *o, name));
    }
    resp
}
/// Hands a recording to the editor, or only opens it.
fn editor(take: Option<&std::path::Path>) {
    let Ok(me) = std::env::current_exe() else { return };
    let mut c = std::process::Command::new(me);
    if let Some(p) = take { c.arg("--take").arg(p); }
    let _ = c.spawn();
}

impl Face for Rec {
    fn think(&mut self, win: &mut Win) {
        self.news();
        if std::mem::take(&mut self.front) { win.front = true; }
        if std::mem::take(&mut self.down) { win.min = true; }
    }
    fn show(&mut self, ui: &mut Ui, win: &mut Win) {
        self.look(ui.ctx());
        self.awake = win.focused || !self.state.on;
        // The window gets shorter while it works.
        let want = vec2(W, if self.state.on { LOW } else { TALL - if asks() { 42.0 } else { 0.0 } + if self.wish.keep { 70.0 } else { 0.0 } });
        if want != self.size { self.size = want; win.size = Some(want); }
        self.body(ui, win);
        if self.run.is_some() { ui.ctx().request_repaint_after(Duration::from_millis(if self.state.on && !win.focused { 500 } else { 100 })); }
        if self.listed.elapsed().as_secs() > 4 && win.focused && !self.state.on { self.lists(); }
        if self.wish != self.saved { self.saved = self.wish.clone(); store::keep("recorder.json", &self.wish); }
    }
    fn tick(&mut self) -> Option<Duration> { Some(Duration::from_millis(if self.run.is_some() { 250 } else { 2000 })) }
    fn close(&mut self) -> bool { true }
    fn done(&self) -> bool { self.quit }
    fn bye(&mut self, _: egui::Vec2, _: bool) {
        self.run = None;
        store::keep("recorder.json", &self.wish);
    }
    fn zoom(&self) -> f32 { if self.set.large { 1.15 } else { 1.0 } }
}
