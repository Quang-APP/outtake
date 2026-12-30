//! The shelf of helpers. Each does a piece of editing in one go, and leaves ordinary keys and clips that can be changed or undone.
use super::*;
use crate::ui::{icons::*, theme::*, widgets::*};
use egui::{Align2, Id as Eid, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use outtake_engine::{speech, tools};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// Work that goes on in the background, for one helper.
pub struct Work { id: &'static str, done: Arc<AtomicU32>, stop: Arc<AtomicBool> }
impl Work { pub fn id(&self) -> &'static str { self.id } pub fn part(&self) -> f32 { self.done.load(Relaxed) as f32 / 1000.0 } }
impl Drop for Work { fn drop(&mut self) { self.stop.store(true, Relaxed); } }
pub type Then = Box<dyn FnOnce(&mut Editor) + Send>;
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Opts { below: f32, least: f32, follow: u8, apart: bool, zoom: f32, every: u8, cut: bool, length: f32, lang: u8, quality: u8, look: u8, per: u8 }
impl Default for Opts { fn default() -> Opts { Opts { below: -38.0, least: 0.6, follow: 0, apart: true, zoom: 0.6, every: 1, cut: false, length: 30.0, lang: 0, quality: 1, look: 0, per: 0 } } }

impl Editor {
    /// Runs something slow beside the window, then does what it gives back.
    pub fn work(&mut self, id: &'static str, f: impl FnOnce(&dyn Fn(f32), &dyn Fn() -> bool) -> Option<Then> + Send + 'static) {
        let (done, stop) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (d, s, tx, wake, generation) = (done.clone(), stop.clone(), self.tx.clone(), self.st.wake.clone(), self.generation);
        self.works.push(Work { id, done, stop });
        std::thread::spawn(move || {
            let w = wake.clone();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&|x| { let n = (x.clamp(0.0, 1.0) * 1000.0) as u32; if d.swap(n, Relaxed) != n { w(); } }, &|| s.load(Relaxed)))).unwrap_or(None);
            let _ = tx.send(News::Worked(generation, id, if s.load(Relaxed) { None } else { r }));
            wake();
        });
    }
    /// The sounds in which somebody speaks: those that are chosen, else the tracks that say so, else the microphone, else all.
    fn voices(&self) -> Vec<Id> {
        let p = self.p();
        let mine: Vec<Id> = p.tied(&self.sel).into_iter().filter(|i| p.clip(*i).is_some_and(|c| c.is_sound())).collect();
        let named: Vec<Id> = mine.iter().copied().filter(|i| p.clip(*i).is_some_and(|c| c.name == "Mic")).collect();
        if !named.is_empty() { return named; }
        if !mine.is_empty() { return mine; }
        let of = |f: &dyn Fn(&Track) -> bool| p.sounds.iter().filter(|t| f(t)).flat_map(|t| t.clips.iter().map(|c| c.id)).collect::<Vec<_>>();
        let v = of(&|t| t.speech);
        if !v.is_empty() { return v; }
        let v: Vec<Id> = p.clips().filter(|c| c.is_sound() && c.name == "Mic").map(|c| c.id).collect();
        if !v.is_empty() { return v; }
        of(&|_| true)
    }
    fn pictures(&self) -> Vec<Arc<Clip>> { let p = self.p(); self.sel.iter().filter_map(|i| p.clip(*i)).filter(|c| !c.is_sound()).cloned().collect() }
    /// The film that is chosen, or the lowest one under the playhead.
    fn film(&self) -> Option<Arc<Clip>> { let p = self.p(); self.pictures().into_iter().find(|c| matches!(c.what, What::Film { .. })).or_else(|| p.pictures.iter().find_map(|t| t.at(self.t).map(|i| t.clips[i].clone()).filter(|c| matches!(c.what, What::Film { .. })))) }

    fn cut_pauses(&mut self) {
        let (p, ids, o) = (self.p().clone(), self.voices(), self.set.tools.clone());
        if ids.is_empty() { self.say(tr("There is no voice to listen to yet"), true); return; }
        self.work("pauses", move |tell, stop| {
            let mut files: Vec<(Id, usize)> = ids.iter().filter_map(|i| match p.clip(*i)?.what { What::Sound { media, stream } => Some((media, stream)), _ => None }).collect();
            files.sort_unstable();
            files.dedup();
            let mut all = std::collections::HashMap::new();
            for (n, k) in files.iter().enumerate() { if stop() { return None; } tell(n as f32 / files.len() as f32 + 0.05); let path = PathBuf::from(&p.media(k.0)?.path); all.insert(*k, outtake_sound::listen::silences(&path, k.1, o.below, 0.05, 0.12).unwrap_or_default()); }
            let v = tools::pauses(&p, &ids, from_secs(o.least as f64), &|m, s| all.get(&(m, s)).cloned().unwrap_or_default());
            Some(Box::new(move |ed: &mut Editor| {
                if v.is_empty() { ed.say(tr("No pause is long enough"), true); return; }
                let sum: T = v.iter().map(|x| x.1 - x.0).sum();
                ed.change(tr("Cut out the pauses"), None, |p| tools::cut_pauses(p, &v));
                ed.say(format!("{} {}, {:.0} s {}", v.len(), tr("pauses cut"), secs(sum), tr("shorter")), false);
            }) as Then)
        });
    }
    fn stand_up(&mut self) {
        let (p, o) = (self.p().clone(), self.set.tools.clone());
        let films: Vec<Arc<Clip>> = p.pictures.iter().flat_map(|t| t.clips.iter()).filter(|c| matches!(c.what, What::Film { .. })).cloned().collect();
        let takes: std::collections::HashMap<Id, Arc<Take>> = self.feed.takes.iter().map(|(k, v)| (*k, v.clone())).collect();
        self.work("vertical", move |tell, stop| {
            let mut paths = std::collections::HashMap::new();
            let n = films.len().max(1) as f32;
            for (i, c) in films.iter().enumerate() {
                let Some(m) = c.what.media().and_then(|m| p.media(m)) else { continue };
                let half = (9.0 / 16.0) / (m.w.max(1) as f32 / m.h.max(1) as f32) * 0.5;
                let (a, z) = (us(c.from), us(c.from + c.span()));
                let v: Vec<(i64, f32, f32)> = match (o.follow, takes.get(&m.id)) {
                    (2, _) => vec![],
                    (1, Some(t)) => t.path.iter().filter(|x| x.0 >= a && x.0 <= z).map(|x| (x.0, x.1, 1.0)).collect(),
                    _ => tools::action(Path::new(&m.path), a, z, stop, &|x| tell((i as f32 + x) / n))?,
                };
                let v: Vec<(T, f32, f32)> = v.into_iter().map(|(t, x, k)| (tools::when(c, from_us(t)), x, k)).collect();
                paths.insert(c.id, tools::calm(&v, half, c.long));
            }
            Some(Box::new(move |ed: &mut Editor| {
                ed.change(tr("Wide to vertical"), None, |p| { tools::reshape(p, 1080, 1920, &paths); if o.apart && !p.name.ends_with("9:16") { p.name = format!("{} 9:16", p.name); } });
                if o.apart && let Some(x) = &mut ed.open { x.path = None; }
                ed.look.back();
            }) as Then)
        });
    }
    fn zoom_clicks(&mut self) {
        let Some(c) = self.film() else { self.say(tr("Choose a recording first"), true); return };
        let Some(t) = c.what.media().and_then(|m| self.feed.takes.get(&m)).cloned() else { self.say(tr("Only recordings made with this app know where you clicked"), true); return };
        let (a, z) = (us(c.from), us(c.from + c.span()));
        let clicks: Vec<(T, f32, f32)> = t.clicks.iter().filter(|k| k.0 >= a && k.0 < z).map(|k| { let (x, y) = if k.2 > 0.0 || k.3 > 0.0 { (k.2, k.3) } else { t.at(k.0).unwrap_or((0.5, 0.5)) }; (tools::when(&c, from_us(k.0)), x, y) }).collect();
        let k = self.set.tools.zoom;
        let n = self.change(tr("Zoom to the clicks"), None, |p| tools::zoom_to(p, c.id, &clicks, k));
        self.sel = vec![c.id];
        if n == 0 { self.say(tr("Nobody clicked in this part"), false); } else { self.say(format!("{n} {}", tr("zooms added")), false); }
    }
    fn beats(&mut self) {
        let p = self.p().clone();
        // The chosen sound, or the longest one that nobody speaks in.
        let c = self.sel.iter().filter_map(|i| p.clip(*i)).find(|c| c.is_sound()).or_else(|| p.sounds.iter().filter(|t| !t.speech).flat_map(|t| &t.clips).max_by_key(|c| c.long)).cloned();
        let Some(c) = c else { self.say(tr("Put some music on the timeline first"), true); return };
        let What::Sound { media, stream } = c.what else { return };
        let Some(path) = p.media(media).map(|m| PathBuf::from(&m.path)) else { return };
        let o = self.set.tools.clone();
        let cut: Vec<Id> = self.pictures().iter().map(|c| c.id).collect();
        self.work("beats", move |tell, _| {
            tell(0.3);
            let r = outtake_sound::listen::beats(&path, stream);
            Some(Box::new(move |ed: &mut Editor| {
                let Some((bpm, v)) = r else { ed.say(tr("There is no clear beat in it"), true); return };
                let v: Vec<T> = v.into_iter().step_by(o.every.max(1) as usize).map(from_secs).filter(|t| *t >= c.from && *t < c.from + c.span()).map(|t| ed.p().fps.snap(c.at + tools::when(&c, t))).collect();
                ed.change(tr("Marks on the beat"), None, |p| {
                    for t in &v { if !p.marks.iter().any(|m| m.t == *t) { p.marks.push(Mark { t: *t, name: String::new(), color: 6 }); } }
                    p.marks.sort_by_key(|m| m.t);
                    if o.cut { for t in &v { let ids: Vec<Id> = p.clips().filter(|c| c.at < *t && c.end() > *t && p.track_of(c.id).is_some_and(|k| p.pictures.iter().any(|x| x.id == k.id && x.clips.iter().any(|y| cut.contains(&y.id))))).map(|c| c.id).collect(); p.split(&p.tied(&ids), *t); } }
                });
                ed.say(format!("{} {}, {bpm:.0} {}", v.len(), tr("marks"), tr("beats a minute")), false);
            }) as Then)
        });
    }
    fn big_moment(&mut self) {
        let p = self.p().clone();
        let c = self.pictures().into_iter().find(|c| c.at <= self.t && c.end() > self.t).or_else(|| p.pictures.iter().find_map(|t| t.at(self.t).map(|i| t.clips[i].clone())));
        let Some(c) = c else { self.say(tr("Put the playhead on the clip first"), true); return };
        let t = self.t;
        let sound = library::made_file("impact").and_then(|f| import::look(&f).ok());
        self.change(tr("A big moment"), None, |p| { tools::punch(p, c.id, t - c.at); if let Some(m) = sound { let m = p.add_media(m); p.add_file(m, t, None, None); } });
        self.sel = vec![c.id];
    }
    fn compare(&mut self) {
        let mut v = self.pictures();
        v.sort_by_key(|c| c.at);
        if v.len() != 2 { self.say(tr("Choose two clips: how it was, and how it is now"), true); return; }
        let id = self.change(tr("Before and after"), None, |p| tools::compare(p, v[0].id, v[1].id, [tr("Before"), tr("After")]));
        self.sel = id.into_iter().collect();
        self.go(v[0].at);
    }
    fn timelapse(&mut self) {
        let Some(c) = self.film() else { self.say(tr("Choose a clip first"), true); return };
        let want = self.set.tools.length;
        let rate = secs(c.span()) as f32 / want;
        if rate < 1.05 { self.say(tr("This clip is not longer than that"), true); return; }
        self.change(tr("Timelapse"), None, |p| { let other: Vec<Id> = p.tied(&[c.id]).into_iter().filter(|i| p.clip(*i).is_some_and(|c| c.is_sound())).collect(); p.remove(&other, false); p.pace(&[c.id], rate); });
        self.sel = vec![c.id];
        self.say(format!("{} {}×", tr("Speed"), if rate < 10.0 { (rate * 10.0).round() / 10.0 } else { rate.round() }), false);
    }
    fn good_voice(&mut self) {
        let ids = self.voices();
        if ids.is_empty() { self.say(tr("There is no voice to listen to yet"), true); return; }
        self.change(tr("A good voice"), None, |p| {
            for id in &ids { for (k, v) in [("denoise", 0.8), ("voice", 0.6), ("level", 0.6)] { let n = p.id(); if let Some(c) = p.clip_mut(*id) && !c.tone.fx.iter().any(|f| f.kind == k) { let mut f = Fx::new(n, k); f.p[0] = v.into(); c.tone.fx.push(f); } } }
            let speech: Vec<Id> = p.sounds.iter().filter(|t| t.clips.iter().any(|c| ids.contains(&c.id))).map(|t| t.id).collect();
            for t in p.sounds.iter_mut() { let s = speech.contains(&t.id); let t = Arc::make_mut(t); if s { t.speech = true; } else if t.duck == 0.0 { t.duck = 0.65; } }
        });
        self.say(tr("The voice is clean now, and everything else steps back while somebody speaks"), false);
    }
}

/// The looks a subtitle can have, and how high it stands in a wide and in a tall picture.
pub fn looks() -> [(&'static str, fn() -> Text); 4] {
    const K: [f32; 4] = [0.05, 0.05, 0.06, 1.0];
    const Y: [f32; 4] = [1.0, 0.84, 0.16, 1.0];
    fn t(font: &str, size: f32) -> Text { Text { font: font.into(), size, width: 0.86, ..Default::default() } }
    [("Colour follows", || Text { edge: 0.09, edge_color: K, gap: 0.01, spoken: Spoken::Grow, spoken_color: Y, ..t("Montserrat", 0.062) }),
     ("Box follows", || Text { edge: 0.05, edge_color: K, spoken: Spoken::Box, spoken_color: [0.93, 0.35, 0.2, 1.0], ..t("Archivo Black", 0.056) }),
     ("Word by word", || Text { edge: 0.1, edge_color: K, caps: true, spoken: Spoken::Reveal, spoken_color: Y, ..t("Anton", 0.075) }),
     ("Quiet", || Text { back: Some([0.03, 0.03, 0.04, 0.72]), back_round: 0.2, back_pad: 0.28, ..t("Archivo Narrow", 0.045) })]
}
fn stand(tall: bool, look: usize) -> f32 { match (tall, look) { (true, _) => 0.2, (false, 3) => 0.41, _ => 0.36 } }
impl Editor {
    fn model(&self) -> &'static speech::Model { &speech::MODELS[(self.set.tools.quality as usize).min(1)] }
    fn fetch(&mut self) {
        let m = self.model();
        self.work("subs", move |tell, stop| {
            let r = m.fetch(tell, stop);
            if stop() { return None; }
            Some(Box::new(move |ed: &mut Editor| match r { Ok(()) => { ed.say(tr("Ready. From now on it works without the internet."), false); ed.subtitles(); } Err(e) => ed.fail(i18n::find(&e)) }) as Then)
        });
    }
    fn subtitles(&mut self) {
        let (p, ids, o, m) = (self.p().clone(), self.voices(), self.set.tools.clone(), self.model());
        if ids.is_empty() { self.say(tr("There is no voice to listen to yet"), true); return; }
        self.work("subs", move |tell, stop| {
            // Every file once, however often it was cut.
            let mut files: Vec<(Id, usize, Vec<(f64, f64)>)> = vec![];
            let clips: Vec<Arc<Clip>> = ids.iter().filter_map(|i| p.clip(*i)).filter(|c| c.on).cloned().collect();
            for c in &clips { if let What::Sound { media, stream } = c.what { let r = (secs(c.from), secs(c.from + c.span())); match files.iter_mut().find(|f| (f.0, f.1) == (media, stream)) { Some(f) => f.2.push(r), None => files.push((media, stream, vec![r])) } } }
            let n = files.len().max(1) as f32;
            let mut words: Vec<(String, T, T, bool)> = vec![];
            for (i, (media, stream, mut v)) in files.into_iter().enumerate() {
                let path = PathBuf::from(&p.media(media)?.path);
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut parts: Vec<(f64, f64)> = vec![];
                for r in v { match parts.last_mut() { Some(l) if r.0 <= l.1 + 0.05 => l.1 = l.1.max(r.1), _ => parts.push(r) } }
                // It need not listen where it is quiet.
                for (a, z) in outtake_sound::listen::silences(&path, stream, -48.0, 1.0, 0.25).unwrap_or_default() { parts = parts.into_iter().flat_map(|(x, y)| if z <= x || a >= y { vec![(x, y)] } else { [(x, a), (z, y)].into_iter().filter(|r| r.1 - r.0 > 0.1).collect() }).collect(); }
                let heard = match speech::hear(m, &path, stream, &parts, ["vi", "en", "auto"][(o.lang as usize).min(2)], &|x| tell((i as f32 + x) / n), stop) { Ok(v) => v, Err(_) if stop() => return None, Err(e) => return Some(Box::new(move |ed: &mut Editor| ed.fail(i18n::find(&e))) as Then) };
                for c in clips.iter().filter(|c| matches!(c.what, What::Sound { media: a, stream: b } if (a, b) == (media, stream))) {
                    for w in &heard {
                        let mid = from_secs((w.from + w.to) / 2.0);
                        if mid < c.from || mid >= c.from + c.span() { continue; }
                        let (a, z) = (tools::when(c, from_secs(w.from).max(c.from)), tools::when(c, from_secs(w.to).min(c.from + c.span())));
                        words.push((w.s.clone(), c.at + a.min(z), c.at + a.max(z), w.end));
                    }
                }
            }
            words.sort_by_key(|w| w.1);
            Some(Box::new(move |ed: &mut Editor| ed.write_down(words)) as Then)
        });
    }
    fn write_down(&mut self, words: Vec<(String, T, T, bool)>) {
        if words.is_empty() { self.say(tr("No words were heard"), true); return; }
        let o = self.set.tools.clone();
        let tall = self.p().h > self.p().w;
        let lines = speech::lines(&words, if tall { 20 } else if o.look == 3 { 42 } else { 30 }, match o.per { 1 => 3, 2 => 1, _ => 0 });
        self.put_lines(lines);
    }
    fn put_lines(&mut self, lines: Vec<Vec<Word>>) {
        let n = lines.len();
        let k = (self.set.tools.look as usize).min(3);
        let tall = self.p().h > self.p().w;
        let mut look = looks()[k].1();
        if tall { look.size *= 0.72; }
        let ids = self.change(tr("Subtitles"), None, |p| speech::lay(p, lines, &look, stand(tall, k)));
        if let Some(i) = ids.first() { let i = *i; self.sel = vec![i]; let at = self.p().clip(i).map(|c| c.at + c.long / 2); if let Some(t) = at { self.go(t); } }
        self.say(format!("{n} {}", tr("lines written. Click one to correct it.")), false);
    }
    pub fn adopt(&mut self, f: PathBuf) { self.work("subs", move |tell, _| { tell(0.5); let r = speech::adopt(&f); Some(Box::new(move |ed: &mut Editor| match r { Ok(_) => ed.say(tr("Ready. From now on it works without the internet."), false), Err(e) => ed.fail(i18n::find(&e)) }) as Then) }); }
    /// Reads a file of subtitles.
    pub fn read_lines(&mut self, f: &Path) {
        let s = match std::fs::read(f) { Ok(b) => String::from_utf8_lossy(&b).into_owned(), Err(e) => { self.fail(e.to_string()); return; } };
        let l = speech::read_srt(&s);
        if l.is_empty() { self.say(tr("There are no subtitles in this file"), true); } else { if self.open.is_none() { self.start(1920, 1080); } self.put_lines(l); }
    }
    pub fn save_lines(&mut self, to: &Path) { match store::write(to, speech::srt(self.p()).as_bytes()) { Ok(()) => { self.say(tr("Subtitles saved"), false); if let Some(t) = self.toasts.last_mut() { t.open = Some(to.into()); } } Err(e) => self.fail(e.to_string()) } }
}
fn looks_row(ui: &mut Ui, ed: &mut Editor, o: &mut Opts, w: f32) {
    let g = 6.0;
    let tw = ((w - g) / 2.0).floor();
    for r in 0..2 { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = g; for i in r * 2..r * 2 + 2 {
        let (name, make) = looks()[i];
        let (b, resp) = ui.allocate_exact_size(vec2(tw, (tw * 9.0 / 16.0).round()), Sense::click());
        let on = o.look == i as u8;
        let hot = library::hover_time(ui, &resp).map(|s| s % 2.0);
        let tex = ed.tiles.show(&ed.st, &mut ed.comp, ui.ctx(), &format!("caption {i} {}", ed.set.lang as u8), hot, 1.1, |p| {
            p.back = [0.165, 0.176, 0.188];
            let mut x = make();
            x.s = tr("now watch this").into();
            x.size *= 2.9;
            let v: Vec<&str> = x.s.split_whitespace().collect();
            x.words = v.iter().enumerate().map(|(k, s)| Word { s: s.to_string(), from: SEC * 2 / 3 * k as T, to: SEC * 2 / 3 * (k as T + 1) }).collect();
            let id = p.id();
            p.lay(Clip::new(id, What::Text(Arc::new(x)), 0, 2 * SEC), None);
        });
        if let Some(t) = tex { egui::Image::new((t, b.size())).corner_radius(8).paint_at(ui, b); }
        let k = motion::ease(ui.ctx(), resp.id, on, 0.14);
        ui.painter().rect_stroke(b, 8.0, Stroke::new(1.0 + k, LINE.lerp_to_gamma(TEXT, k.max(if resp.hovered() { 0.4 } else { 0.0 }))), StrokeKind::Inside);
        let resp = resp.on_hover_text(tr(name));
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tr(name)));
        if resp.clicked() { o.look = i as u8; }
    } }); }
}

type Card = (&'static str, Icon, egui::Color32, &'static str, &'static str);
fn cards() -> [Card; 9] {
    [("subs", CAPTIONS, WORDS, "Subtitles", "Writes down what is said, word for word, on your own machine."),
     ("pauses", SCISSORS, FILMS, "Cut out the pauses", "Takes away every stretch in which nobody speaks."),
     ("vertical", PHONE, WORDS, "Wide to vertical", "Makes a short of it, and the picture follows what happens."),
     ("clicks", CLICKS, FIGURE, "Zoom to the clicks", "Goes close to where you clicked while recording."),
     ("voice", SPEECH, SOUNDS, "A good voice", "No noise, even loudness, and the music steps back."),
     ("beats", ACTIVITY, SOUNDS, "Marks on the beat", "Finds the beat of the music, for cuts that fit."),
     ("moment", ZAP, REC, "A big moment", "Closer, a shake, split colours and a hit, right at the playhead."),
     ("compare", COMPARE, STILL, "Before and after", "Two clips in one picture, with a line that wanders across."),
     ("lapse", CLOCK, ADJUST, "Timelapse", "A long recording in half a minute.")]
}
pub fn names() -> Vec<&'static str> { cards().iter().flat_map(|c| [c.3, c.4]).collect() }
pub fn show(ui: &mut Ui, ed: &mut Editor) {
    library::head(ui, tr("Tools"));
    ui.add_space(4.0);
    let open_id = Eid::unique("tool-open");
    let open: Option<&'static str> = ui.data(|d| d.get_temp(open_id)).unwrap_or(None);
    let mut o = ed.set.tools.clone();
    let mut go = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let w = ui.available_width() - 8.0;
        for (id, icon, col, name, about) in cards() {
            let busy = ed.works.iter().find(|w| w.id == id).map(|w| w.done.load(Relaxed) as f32 / 1000.0);
            let k = motion::ease(ui.ctx(), Eid::unique(("tool", id)), open == Some(id), 0.2);
            let top = ui.cursor().min;
            let base = ui.painter().add(egui::Shape::Noop);
            let g = ui.painter().layout(tr(about).into(), font(12.0), DIM, w - 62.0);
            let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0 + g.size().y), Sense::click());
            let h = motion::ease(ui.ctx(), resp.id, resp.hovered(), 0.12);
            let b = Rect::from_min_size(r.min + vec2(9.0, 10.0), Vec2::splat(34.0));
            ui.painter().rect_filled(b, 9.0, col.gamma_multiply(0.24 + 0.12 * h));
            icon.live(ui.painter(), &resp, b.center(), 17.0, false, col.lerp_to_gamma(egui::Color32::WHITE, 0.35));
            ui.painter().text(pos2(r.left() + 54.0, r.top() + 17.0), Align2::LEFT_CENTER, tr(name), bold(13.0), TEXT);
            ui.painter().galley(pos2(r.left() + 54.0, r.top() + 27.0), g, DIM);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(name)));
            if resp.clicked() { ui.data_mut(|d| d.insert_temp(open_id, if open == Some(id) { None } else { Some(id) })); }
            if k > 0.0 {
                let body = egui::UiBuilder::new().id_salt(id).max_rect(Rect::from_min_size(pos2(r.left() + 10.0, r.bottom() + 2.0), vec2(w - 20.0, 400.0)));
                let mut u = ui.new_child(body);
                u.set_opacity(k);
                u.set_clip_rect(u.clip_rect().intersect(Rect::from_min_max(top, pos2(r.right(), r.bottom() + 2.0 + ui.data(|d| d.get_temp::<f32>(Eid::unique(("tool-h", id)))).unwrap_or(0.0) * k))));
                u.spacing_mut().item_spacing.y = 5.0;
                if id == "subs" { subs(&mut u, ed, &mut o, w - 20.0); } else { options(&mut u, id, &mut o, w - 20.0); }
                if let Some(x) = busy {
                    let (r, _) = u.allocate_exact_size(vec2(w - 20.0, 32.0), Sense::hover());
                    u.painter().rect_filled(r, 9.0, HOVER);
                    let f = if motion::calm() { x } else { u.ctx().animate_value_with_time(Eid::unique(("tool-p", id)), x, 0.2) };
                    u.painter().with_clip_rect(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())).intersect(u.clip_rect())).rect_filled(r, 9.0, col.gamma_multiply(0.7));
                    u.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, tr("Working…"), bold(12.5), TEXT);
                    let x = u.interact(Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), Vec2::splat(24.0)), Eid::unique(("tool-x", id)), Sense::click()).on_hover_text(tr("Stop"));
                    X.live(u.painter(), &x, pos2(r.right() - 16.0, r.center().y), 14.0, false, TEXT);
                    if x.clicked() { ed.works.retain(|w| w.id != id); }
                } else if button_w(&mut u, None, &if id == "subs" && !speech::MODELS[(o.quality as usize).min(1)].here() { format!("{} {} MB", tr("Download"), speech::MODELS[(o.quality as usize).min(1)].bytes >> 20) } else { tr("Do it").to_string() }, true, Some(w - 20.0)).clicked() { go = Some(id); }
                if id == "subs" && busy.is_none() { after_subs(&mut u, ed, &o, w - 20.0); }
                let high = u.min_rect().height() + 12.0;
                ui.data_mut(|d| d.insert_temp(Eid::unique(("tool-h", id)), high));
                ui.allocate_space(vec2(w, high * k - 4.0));
            }
            let all = Rect::from_min_max(top, pos2(top.x + w, ui.cursor().min.y - 6.0 + 2.0));
            // What has just been opened is pulled into sight.
            if open == Some(id) && k < 1.0 { ui.scroll_to_rect(all, None); }
            ui.painter().set(base, egui::Shape::Vec(vec![egui::Shape::rect_filled(all, 11.0, RAISED.gamma_multiply(0.55 + 0.35 * h.max(k))), egui::Shape::rect_stroke(all, 11.0, Stroke::new(1.0, LINE.lerp_to_gamma(HOVER, k)), StrokeKind::Inside)]));
        }
        ui.add_space(12.0);
    });
    if o != ed.set.tools { ed.set.tools = o; }
    match go { Some("subs") => if ed.model().here() { ed.subtitles() } else { ed.fetch() }, Some("pauses") => ed.cut_pauses(), Some("vertical") => ed.stand_up(), Some("clicks") => ed.zoom_clicks(), Some("beats") => ed.beats(), Some("moment") => ed.big_moment(), Some("compare") => ed.compare(), Some("lapse") => ed.timelapse(), Some("voice") => ed.good_voice(), _ => {} }
}
fn subs(ui: &mut Ui, ed: &mut Editor, o: &mut Opts, w: f32) {
    pick(ui, &mut o.lang, &[(0, tr("Vietnamese")), (1, tr("English")), (2, tr("Listen first"))], w);
    pick(ui, &mut o.quality, &[(0, tr("Quick")), (1, tr("Careful"))], w);
    pick(ui, &mut o.per, &[(0, tr("Lines")), (1, tr("3 words")), (2, tr("1 word"))], w);
    looks_row(ui, ed, o, w);
}
fn after_subs(ui: &mut Ui, ed: &mut Editor, o: &Opts, w: f32) {
    let m = &speech::MODELS[(o.quality as usize).min(1)];
    if !m.here() {
        ui.set_max_width(w);
        note(ui, tr("Only this once. Nothing you say leaves your machine."));
        if button_w(ui, Some(FOLDER), tr("I have the file already"), false, Some(w)).clicked() { ed.pick(Pick::Speech); }
    } else if ed.open.is_some() && ed.p().pictures.iter().any(|t| t.name == speech::TRACK && !t.clips.is_empty()) && button_w(ui, Some(EXPORT), tr("Save as .srt"), false, Some(w)).clicked() { ed.pick(Pick::Lines); }
}
fn options(ui: &mut Ui, id: &str, o: &mut Opts, w: f32) {
    let db = |v: f32| format!("{v:.0} dB");
    let sec = |v: f32| format!("{v:.1} s");
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    let whole = |v: f32| format!("{v:.0} s");
    match id {
        "pauses" => { slide(ui, w, &mut o.below, tr("Quieter than"), -60.0, -15.0, -38.0, &db); slide(ui, w, &mut o.least, tr("For at least"), 0.2, 3.0, 0.6, &sec); }
        "vertical" => { note(ui, tr("Follow")); pick(ui, &mut o.follow, &[(0, tr("Action")), (1, tr("Pointer")), (2, tr("Middle"))], w); toggle(ui, &mut o.apart, tr("Leave the wide one as it is")); }
        "clicks" => slide(ui, w, &mut o.zoom, tr("How close"), 0.2, 2.0, 0.6, &pct),
        "beats" => { pick(ui, &mut o.every, &[(1, tr("Each")), (2, tr("Every 2nd")), (4, tr("Every 4th"))], w); toggle(ui, &mut o.cut, tr("Cut the chosen clips there too")); }
        "lapse" => slide(ui, w, &mut o.length, tr("Length"), 5.0, 180.0, 30.0, &whole),
        _ => {}
    }
}
fn slide(ui: &mut Ui, w: f32, v: &mut f32, name: &str, a: f32, z: f32, def: f32, show: &dyn Fn(f32) -> String) { if let Some(n) = inspect::free(ui, Eid::unique(("tool", name.to_string())), w, *v, name, a, z, def, show) { *v = n; } }
