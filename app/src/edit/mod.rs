//! The editor: what is open, what is chosen, and everything that can be done with it.
pub mod ai_setup;
pub mod bar;
pub mod code;
pub mod dialogs;
pub mod follow;
pub mod home;
pub mod inspect;
pub mod library;
pub mod mine;
pub mod preview;
pub mod tiles;
pub mod timeline;
pub mod tools;

use crate::{brand, desk, i18n::{self, tr}, settings::Settings, shell::{Face, Stage, Win}, ui::{motion, theme::*, widgets::*}};
use egui::{Align2, Id as Eid, Key, Order, Pos2, Rect, pos2, vec2};
use outtake_core::{diary, moves::{By, Move}, *};
use outtake_engine::{export, import, play::Player, store, strips::Strips};
use outtake_render::{Comp, Feed};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, mpsc}, time::{Duration, Instant}};

pub struct Step { pub name: String, pub p: Arc<Project>, pub sel: Vec<Id> }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Media, Text, Shapes, Effects, Cuts, Sounds, Tools }
/// A single place on the timeline that is chosen besides clips.
#[derive(Clone, PartialEq, Debug)]
pub enum Spot { None, /// The transition into this clip.
    Cut(Id), Track(Id), Mark(usize) }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Aim { pub clip: Id, pub prop: Prop }

/// What to do with files once it is known what they are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal { /// Only onto the shelf.
    Keep, /// At this time, on this track or where there is room.
    Lay(T, Option<Id>), /// In place of a file that is missing.
    Mend(Id), /// Into a place that a plan keeps free.
    Fill(Id) }
#[derive(Clone, Debug)]
pub enum Pick { Media(Goal), Open, SaveAs, Export, Lut(Id, Id), Shader(Id, Id), Folder, Speech, Lines, AiRoot }
enum News { Said(String), Found(u64, Result<import::Found, (PathBuf, String)>, Goal), Read(u64), Picked(u64, Pick, Vec<PathBuf>), Worked(u64, &'static str, Option<tools::Then>) }

pub enum Dialog { Export(Box<dialogs::Export>), Settings, Ai(Box<ai_setup::Setup>), Keys, Unsaved(After), QuitExport, New, Lost }
#[derive(Clone, PartialEq, Debug)]
pub enum After { Quit, Home, New(u32, u32), Open(PathBuf, Vec<PathBuf>) }
pub struct Toast { pub text: String, pub bad: bool, pub since: Instant, pub open: Option<PathBuf>, /// A fault worth telling: with a button that copies the details.
    pub fault: bool }

pub struct Open { pub p: Arc<Project>, pub path: Option<PathBuf>, pub saved: Arc<Project>, pub saved_disk: Option<u64>, pub undo: Vec<Step>, pub redo: Vec<Step> }
pub struct Editor {
    pub st: Stage, pub set: Settings, saved_set: Settings, set_error: Option<Instant>, pub open: Option<Open>, pub player: Player, pub comp: Comp, pub feed: Feed, pub strips: Strips, pub tiles: tiles::Tiles,
    pub t: T, pub sel: Vec<Id>, pub spot: Spot, /// The keys that are chosen: clip and time counted from its start.
    pub keys: Vec<(Id, T)>, pub aim: Option<Aim>, pub tab: Option<Tab>, pub line: timeline::Line, pub look: preview::View, pub carry: Option<library::Carry>,
    pub clip_board: Vec<(Id, Clip)>, pub fx_board: Option<Clip>, last: Option<(u64, Instant)>, held: bool, jumped: bool,
    pub dialog: Option<Dialog>, pub toasts: Vec<Toast>, pub jobs: Vec<export::Task>, tx: mpsc::Sender<News>, rx: mpsc::Receiver<News>, pub busy: usize, generation: u64, import_cancel: Arc<std::sync::atomic::AtomicBool>, picking: bool, aside: Instant, aside_p: Option<Arc<Project>>, after: Option<After>, quit: bool, pub lost: Vec<store::Saved>, pub recents: Vec<store::Recent>, pub zen: bool, pub typing: bool, pub focus_text: bool, /// The newest effect should be seen in the panel.
    pub focus_fx: bool, front: bool, /// The shader that is being written: its clip and its effect.
    pub code: Option<(Id, Id)>, pub loops: bool, pub speed: f64, pub works: Vec<tools::Work>, /// Light copies: being made, and waiting.
    pub light: Option<(Id, export::Task)>, pub lights: Vec<Id>, retired_jobs:Vec<export::Task>, pub mine: Vec<mine::Mine>,
    /// What waits for a place to follow, the mask whose handles are on the picture (clip and mask), and a mask being drawn.
    kept: bool, pub follow: Option<follow::Bind>, pub mask: Option<(Id, Id)>, pub pen: Option<follow::Pen>,
}

pub fn label(c: &Clip, p: &Project) -> String {
    if !c.name.is_empty() && !c.is_sound() { return c.name.clone(); }
    match &c.what {
        What::Text(t) => { let s = t.s.split_whitespace().collect::<Vec<_>>().join(" "); if s.is_empty() { tr("Text").into() } else { s } }
        What::Shape(s) => tr(s.figure.name()).into(), What::Adjust => tr("Adjustment").into(), What::Keys { .. } => tr("Pressed keys").into(),
        What::Sound { media, .. } => { let n = c.what.media().and_then(|_| p.media(*media)).map_or("", |m| m.name()); if c.name.is_empty() { n.into() } else { format!("{} · {n}", c.name) } }
        _ => c.what.media().and_then(|m| p.media(m)).map_or("", |m| m.name()).into(),
    }
}
pub fn tape(c: &Clip) -> egui::Color32 {
    if c.color > 0 { return TAPES[(c.color as usize - 1) % TAPES.len()]; }
    match c.what { What::Film { .. } => FILMS, What::Image { .. } => STILL, What::Text(_) => WORDS, What::Shape(_) => FIGURE, What::Adjust => ADJUST, What::Sound { .. } => SOUNDS, What::Keys { .. } => TAPES[7] }
}

impl Editor {
    pub fn new(st: Stage, set: Settings) -> Editor {
        i18n::set(set.lang);
        motion::set_calm(set.calm);
        let (tx, rx) = mpsc::channel();
        let empty = Arc::new(Project::new("", 1920, 1080, Fps::new(60)));
        let mut player = Player::new(empty);
        player.out = set.speaker.clone();
        player.loud(set.volume, set.mute);
        let (w, w2) = (st.wake.clone(), st.wake.clone());
        let mut feed = Feed::new(st.gpu.clone(), move || w());
        feed.card = set.card;
        let (t, w) = (tx.clone(), st.wake.clone());
        let _ = crate::door::open("editor", move |s| { let _ = t.send(News::Said(s)); w(); });
        let w3 = st.wake.clone();
        diary::wake(move || w3());
        tests_of_faults(&st);
        let mut e = Editor {
            comp: Comp::new(st.gpu.clone()), feed, strips: Strips::new(move || w2()), tiles: tiles::Tiles::default(), player, saved_set: set.clone(), set, set_error: None, open: None, t: 0, sel: vec![], spot: Spot::None, keys: vec![], aim: None, tab: Some(Tab::Media), line: Default::default(), look: Default::default(), carry: None,
            kept: true, follow: None, mask: None, pen: None, clip_board: vec![], fx_board: None, last: None, held: false, jumped: false, dialog: None, toasts: vec![], jobs: vec![], tx, rx, busy: 0, generation: 0, import_cancel:Arc::new(std::sync::atomic::AtomicBool::new(false)), picking: false, aside: Instant::now(), aside_p: None, after: None, quit: false, lost: store::lost(), recents: store::recents(), zen: false, typing: false, focus_text: false, focus_fx: false, front: false, code: None, loops: false, speed: 1.0, works: vec![], light: None, lights: vec![], retired_jobs:vec![], mine: mine::load(), st,
        };
        if !diary::before(&store::alive).is_empty() { e.fail(tr("Last time the app stopped by itself. The details can be copied and sent to whoever can help.")); }
        e
    }
    pub fn p(&self) -> &Arc<Project> { &self.open.as_ref().unwrap().p }

    // ---- changing things ----

    /// One change, one step back. Changes with the same `key` while the button is held count as one.
    pub fn change<R>(&mut self, name: &str, key: Option<u64>, f: impl FnOnce(&mut Project) -> R) -> R {
        let (held, last) = (self.held, self.last);
        let Some(o) = &mut self.open else { unreachable!() };
        let mut new = (*o.p).clone();
        let r = f(&mut new);
        if new == *o.p { return r; }
        let same = key.is_some_and(|k| last.is_some_and(|l| l.0 == k && (held || l.1.elapsed() < Duration::from_millis(700))));
        if !same || o.undo.is_empty() { o.undo.push(Step { name: name.into(), p: o.p.clone(), sel: self.sel.clone() }); if o.undo.len() > 300 { o.undo.remove(0); } }
        o.redo.clear();
        o.p = Arc::new(new);
        self.last = key.map(|k| (k, Instant::now()));
        self.clean();
        r
    }
    /// Shows a state that is not final yet, while something is pulled.
    pub fn preview(&mut self, p: Project) { if let Some(o) = &mut self.open && *o.p != p { o.p = Arc::new(p); } }
    /// What was shown becomes a step; `base` is how it was before.
    pub fn settle(&mut self, name: &str, base: Arc<Project>) { let sel = self.sel.clone(); if let Some(o) = &mut self.open && *base != *o.p { o.undo.push(Step { name: name.into(), p: base, sel }); o.redo.clear(); } self.last = None; self.clean(); }
    fn clean(&mut self) {
        let p = self.p().clone();
        self.sel.retain(|i| p.clip(*i).is_some());
        if self.mask.is_some_and(|m| p.clip(m.0).is_none_or(|c| c.masks.iter().all(|x| x.id != m.1))) { self.mask = None; }
        self.keys.retain(|k| p.clip(k.0).is_some());
        if self.aim.is_some_and(|a| p.clip(a.clip).is_none_or(|c| c.anim(a.prop).is_none())) { self.aim = None; }
        match self.spot { Spot::Cut(c) if p.clip(c).is_none_or(|c| c.cut.is_none()) => self.spot = Spot::None, Spot::Track(t) if p.track(t).is_none() => self.spot = Spot::None, Spot::Mark(m) if m >= p.marks.len() => self.spot = Spot::None, _ => {} }
    }
    pub fn undo(&mut self) { let Some(o) = &mut self.open else { return }; let Some(s) = o.undo.pop() else { return }; let old = o.p.clone(); o.redo.push(Step { name: s.name.clone(), p: std::mem::replace(&mut o.p, s.p), sel: std::mem::replace(&mut self.sel, s.sel) }); self.last = None; self.clean(); self.media_changes(&old); }
    pub fn redo(&mut self) { let Some(o) = &mut self.open else { return }; let Some(s) = o.redo.pop() else { return }; let old = o.p.clone(); o.undo.push(Step { name: s.name.clone(), p: std::mem::replace(&mut o.p, s.p), sel: std::mem::replace(&mut self.sel, s.sel) }); self.last = None; self.clean(); self.media_changes(&old); }
    pub fn dirty(&self) -> bool { self.open.as_ref().is_some_and(|o| !Arc::ptr_eq(&o.p, &o.saved) && *o.p != *o.saved) }
    pub fn edit(&mut self, name: &str, id: Id, key: Option<u64>, f: impl FnOnce(&mut Clip)) { self.change(name, key, |p| if let Some(c) = p.clip_mut(id) { f(c) }) }

    pub fn first(&self) -> Option<Arc<Clip>> { self.open.as_ref()?.p.clip(*self.sel.first()?).cloned() }
    /// The clips that can be seen together with what was pressed.
    pub fn choose(&mut self, id: Id, more: bool) {
        let ids = self.p().tied(&[id]);
        if more { if self.sel.contains(&id) { self.sel.retain(|i| !ids.contains(i)); } else { self.sel.extend(ids); self.sel.dedup(); } }
        else { self.sel = std::iter::once(id).chain(ids.into_iter().filter(|i| *i != id)).collect(); }
        self.spot = Spot::None;
        self.keys.clear();
    }

    // ---- time ----

    pub fn go(&mut self, t: T) { let t = self.p().fps.snap(t.max(0)); if t != self.t { self.t = t; self.jumped = true; } if self.player.playing() { let r = self.player.rate(); self.player.play(t, r); } }
    /// The same while the playhead is pulled: a little of the sound is heard.
    pub fn scrub(&mut self, t: T) { let was = self.t; if self.player.playing() { self.player.stop(); } self.go(t); if self.t != was && self.set.taste { self.player.taste(self.t); } }
    pub fn play(&mut self, rate: f64) {
        if self.player.playing() && self.player.rate() == rate { self.player.stop(); self.t = self.p().fps.snap(self.player.pos()); self.jumped = true; return; }
        let end = self.p().end();
        if end == 0 { return; }
        if rate > 0.0 && self.t >= end - self.p().fps.one() { self.t = 0; }
        let p = self.p().clone();
        self.player.set(&p);
        self.player.play(self.t, rate);
        self.speed = rate;
    }
    pub fn step(&mut self, by: i64) { let f = self.p().fps; let n = f.frame(self.t) + by; if self.player.playing() { self.player.stop(); } self.go(f.time(n.max(0))); }
    /// To the next cut, mark or end.
    pub fn hop(&mut self, forward: bool) {
        let p = self.p();
        let mut v: Vec<T> = p.clips().flat_map(|c| [c.at, c.end()]).chain(p.marks.iter().map(|m| m.t)).chain([0]).map(|t| p.fps.snap(t)).collect();
        v.sort_unstable();
        let t = if forward { v.into_iter().find(|t| *t > self.t) } else { v.into_iter().rev().find(|t| *t < self.t) };
        if let Some(t) = t { self.go(t); }
    }
    fn follow(&mut self) {
        let p = self.p().clone();
        self.player.set(&p);
        if !self.player.playing() { return; }
        let t = self.player.pos();
        let end = p.end();
        if self.player.rate() > 0.0 && t >= end { if self.loops && end > 0 { self.t = 0; self.jumped = true; let r = self.player.rate(); self.player.play(0, r); } else { self.player.stop(); self.t = p.fps.snap(end); } }
        else if self.player.rate() < 0.0 && t <= 0 { self.player.stop(); self.t = 0; }
        else { self.t = t; }
    }

    // ---- doing things to clips ----

    pub fn split(&mut self) {
        let t = self.t;
        let p = self.p();
        let under = |c: &&Arc<Clip>| c.at < t && c.end() > t;
        // What is chosen, or everything under the playhead.
        let mut ids: Vec<Id> = p.clips().filter(|c| self.sel.contains(&c.id)).filter(under).map(|c| c.id).collect();
        if ids.is_empty() { ids = p.clips().filter(under).map(|c| c.id).collect(); }
        if ids.is_empty() { return; }
        let new = self.change(tr("Cut"), None, |p| p.split(&ids, t));
        if let Some(n) = new.first() { self.sel = std::iter::once(*n).chain(new.iter().copied().skip(1)).collect(); }
    }
    pub fn delete(&mut self, close: bool) {
        if !self.keys.is_empty() { let k = std::mem::take(&mut self.keys); self.change(tr("Remove keys"), None, |p| for (id, t) in k { if let Some(c) = p.clip_mut(id) { c.each_anim(|a| if let Some(i) = a.near(t, 0) { a.remove(i) }); } }); return; }
        match self.spot.clone() {
            Spot::Cut(c) if self.sel.is_empty() => { self.edit(tr("Remove transition"), c, None, |c| c.cut = None); return; }
            Spot::Mark(m) if self.sel.is_empty() => { self.change(tr("Remove mark"), None, |p| if m < p.marks.len() { p.marks.remove(m); }); return; }
            _ => {}
        }
        let ids = self.sel.clone();
        if ids.is_empty() { return; }
        let last = self.p().clips().filter(|c| !ids.contains(&c.id)).map(|c| c.end()).max();
        let past = self.p().clips().filter(|c| ids.contains(&c.id)).map(|c| c.at).min();
        self.change(tr("Delete"), None, |p| p.remove(&ids, close));
        if close && last > past && Some(self.p().end()) >= last { self.say(tr("Other clips lie over that gap, so it stays open"), false); }
    }
    pub fn copy(&mut self) { let p = self.p(); let mut v: Vec<(Id, Clip)> = p.tracks().flat_map(|t| t.clips.iter().filter(|c| self.sel.contains(&c.id)).map(|c| (t.id, (**c).clone()))).collect(); v.sort_by_key(|c| c.1.at); if !v.is_empty() { self.clip_board = v; } self.fx_board = self.first().map(|c| (*c).clone()); }
    pub fn paste(&mut self) { let (v, t) = (self.clip_board.clone(), self.t); if v.is_empty() { return; } let new = self.change(tr("Paste"), None, |p| p.paste(&v, t)); self.sel = new; }
    pub fn double(&mut self) { self.copy(); let end = self.p().clips().filter(|c| self.sel.contains(&c.id)).map(|c| c.end()).max(); let v = self.clip_board.clone(); if let Some(t) = end && !v.is_empty() { let new = self.change(tr("Duplicate"), None, |p| p.paste(&v, t)); self.sel = new; } }
    /// Gives the chosen clips the look of the copied one.
    pub fn paste_look(&mut self) {
        let Some(from) = self.fx_board.clone() else { return };
        let ids = self.sel.clone();
        self.change(tr("Paste look"), None, |p| for id in ids {
            let mut n = p.next;
            let Some(c) = p.clip_mut(id) else { continue };
            if c.is_sound() != from.is_sound() { continue; }
            if from.is_sound() { c.tone = from.tone.clone(); } else { (c.fx, c.blend, c.smear, c.enter, c.leave, c.place) = (from.fx.clone(), from.blend, from.smear, from.enter, from.leave, from.place.clone()); }
            for f in c.fx.iter_mut().chain(&mut c.tone.fx) { f.id = n; n += 1; }
            let long = c.long;
            c.each_anim(|a| a.keys.retain(|k| k.t <= long));
            p.next = n;
        });
    }
    pub fn mark(&mut self) { let t = self.t; let at = self.p().marks.iter().position(|m| (m.t - t).abs() < SEC / 100); self.change(tr("Mark"), None, |p| match at { Some(i) => { p.marks.remove(i); } None => { p.marks.push(Mark { t, name: String::new(), color: 0 }); p.marks.sort_by_key(|m| m.t); } }); }
    /// Pulls an edge of the chosen clips to the playhead.
    pub fn trim_to(&mut self, left: bool) {
        let (t, ids) = (self.t, self.sel.clone());
        let ids = if ids.is_empty() { self.p().clips().filter(|c| c.at < t && c.end() > t).map(|c| c.id).collect() } else { ids };
        self.change(tr("Trim"), None, |p| { let Some(c) = ids.first().and_then(|i| p.clip(*i)) else { return }; let by = t - if left { c.at } else { c.end() }; if t > c.at && t < c.end() { p.trim(&ids, left, by, true); } });
        if left { let at = ids.first().and_then(|i| self.p().clip(*i)).map(|c| c.at); if let Some(at) = at { self.go(at); } }
    }
    pub fn lay(&mut self, name: &str, make: impl FnOnce(&mut Project) -> Clip, on: Option<Id>) -> Id {
        let (id, _) = self.change(name, None, |p| { let c = make(p); let id = c.id; let on = on.or_else(|| p.pictures.iter().rposition(|t| !t.clips.is_empty()).map(|i| p.pictures[if p.pictures[i].free(c.at, c.end(), &[]) { i } else { (i + 1).min(p.pictures.len() - 1) }].id)); (id, p.lay(c, on)) });
        self.sel = vec![id];
        self.spot = Spot::None;
        // What flies in would be invisible at its first moment: look at it once it has arrived.
        if !self.player.playing() && let Some(c) = self.p().clip(id).cloned() {
            let l = match &c.what { What::Text(t) => t.enter.map_or(0, |e| e.2), _ => 0 }.max(c.enter.map_or(0, |e| e.1));
            if l > 0 && (c.at..c.at + l).contains(&self.t) { self.go(c.at + (l + SEC / 20).min(c.long - 1)); }
        }
        id
    }
    pub fn add_effect(&mut self, kind: &str) {
        let sound = fx::sound_effect(kind).is_some();
        let ids = self.meant(sound);
        if ids.is_empty() { self.say(tr("Choose a clip first"), false); return; }
        self.change(tr("Effect"), None, |p| for id in &ids { let n = p.id(); if let Some(c) = p.clip_mut(*id) { let f = Fx::new(n, kind); if sound { c.tone.fx.push(f) } else { c.fx.push(f) } } });
        self.focus_fx = true;
        if kind == "shader" { self.code = self.open.as_ref().and_then(|o| { let c = o.p.clip(ids[0])?; Some((c.id, c.fx.last()?.id)) }); }
        if self.sel.is_empty() { self.sel = ids; }
    }
    /// Which clips an effect is for.
    fn meant(&self, sound: bool) -> Vec<Id> {
        let p = self.p();
        let mut ids: Vec<Id> = p.clips().filter(|c| self.sel.contains(&c.id) && c.is_sound() == sound).map(|c| c.id).collect();
        // Nothing chosen: whatever is under the playhead, on top.
        if ids.is_empty() { let t = self.t; ids = if sound { p.sounds.iter().find_map(|k| k.at(t).map(|i| k.clips[i].id)) } else { p.pictures.iter().rev().find_map(|k| k.at(t).map(|i| k.clips[i].id)) }.into_iter().collect(); }
        ids
    }
    pub fn add_cut(&mut self, kind: &str, on: Option<Id>) {
        let p = self.p();
        // The cut nearest to the playhead among the chosen clips, or among all.
        let t = self.t;
        let all = || p.pictures.iter().flat_map(|k| &k.clips).filter(|c| p.before(c.id).is_some());
        let id = on.or(match self.spot { Spot::Cut(c) => Some(c), _ => None }).or_else(|| all().filter(|c| self.sel.contains(&c.id) || p.before(c.id).is_some_and(|b| self.sel.contains(&b.id))).min_by_key(|c| (c.at - t).abs()).map(|c| c.id)).or_else(|| all().min_by_key(|c| (c.at - t).abs()).map(|c| c.id));
        let Some(id) = id else { self.say(tr("A transition needs two clips that touch"), false); return };
        let room = p.cut_room(id);
        let at = p.clip(id).map_or(0, |c| c.at);
        if room < SHORTEST * 4 { self.say(tr("These clips are too short for a transition"), false); return; }
        let long = (SEC / 2).min(room);
        self.edit(tr("Transition"), id, None, |c| c.cut = Some(Cut { kind: kind.into(), long: c.cut.as_ref().map_or(long, |x| x.long), p: vec![] }));
        (self.sel, self.spot) = (vec![], Spot::Cut(id));
        let _ = at;
    }

    // ---- files ----

    fn persist_settings(&mut self, force: bool) {
        if self.set == self.saved_set { return; }
        if !force && self.set_error.is_some_and(|at| at.elapsed() < Duration::from_secs(3)) { return; }
        match self.set.save_changes(&self.saved_set) {
            Ok(()) => { self.saved_set = self.set.clone(); self.set_error = None; }
            Err(e) => {
                diary::line(&format!("could not save settings: {e}"));
                if self.set_error.is_none() { self.say(tr("Settings couldn't be saved. Check that the settings folder is writable."), true); }
                self.set_error = Some(Instant::now());
            }
        }
    }
    pub fn say(&mut self, s: impl Into<String>, bad: bool) { let text = s.into(); self.toasts.retain(|t| t.text != text); self.toasts.push(Toast { text, bad, since: Instant::now(), open: None, fault: false }); if self.toasts.len() > 4 { self.toasts.remove(0); } }
    /// Something didn't work that should have.
    pub fn fail(&mut self, s: impl Into<String>) { let s = s.into(); diary::line(&format!("told: {s}")); self.say(s, true); if let Some(t) = self.toasts.last_mut() { t.fault = true; } }
    pub fn connect_ai(&mut self) {
        let folder = self.open.as_ref().and_then(|o| o.path.as_ref()?.parent().map(PathBuf::from));
        self.dialog = Some(Dialog::Ai(Box::new(ai_setup::Setup::new(folder))));
    }
    pub fn pick(&mut self, what: Pick) {
        if self.picking { return; }
        self.picking = true;
        let all = |l: &[&[&'static str]]| l.concat();
        let dir = self.set.picked.clone().filter(|p| p.is_dir());
        let name = self.open.as_ref().map_or(String::new(), |o| o.p.name.clone());
        let blank = desk::Ask { title: String::new(), save: false, many: false, folder: false, kinds: vec![], name: String::new(), dir };
        let ask = match &what {
            Pick::Media(g) => desk::Ask { title: tr("Add files").into(), many: !matches!(g, Goal::Mend(_)), kinds: vec![(tr("Video, sound and pictures").into(), all(&[import::FILMS, import::SOUNDS, import::IMAGES, &["srt", "vtt"]]))], ..blank },
            Pick::Open => desk::Ask { title: tr("Open a project").into(), kinds: vec![(tr("Projects").into(), vec![store::EXT])], ..blank },
            Pick::SaveAs => desk::Ask { title: tr("Save the project").into(), save: true, kinds: vec![(tr("Projects").into(), vec![store::EXT])], name: format!("{name}.{}", store::EXT), dir: self.open.as_ref().and_then(|o| o.path.as_ref()?.parent().map(Into::into)).or(blank.dir.clone()).or(Some(store::videos())), ..blank },
            Pick::Export => match &self.dialog { Some(Dialog::Export(e)) => desk::Ask { title: tr("Save the film").into(), save: true, kinds: vec![(e.order.ext().to_uppercase(), vec![e.order.ext()])], name: e.order.path.file_name().unwrap_or_default().to_string_lossy().into(), dir: e.order.path.parent().map(Into::into), ..blank }, _ => { self.picking = false; return } },
            Pick::Lut(..) => desk::Ask { title: tr("Open a LUT").into(), kinds: vec![("LUT".into(), vec!["cube"])], ..blank },
            Pick::Speech => desk::Ask { title: tr("I have the file already").into(), kinds: vec![("Whisper".into(), vec!["bin"])], ..blank },
            Pick::Lines => desk::Ask { title: tr("Save as .srt").into(), save: true, kinds: vec![(tr("Subtitles").into(), vec!["srt"])], name: format!("{name}.srt"), ..blank },
            Pick::Shader(..) => desk::Ask { title: tr("Open a shader").into(), kinds: vec![("Shader".into(), vec!["gdshader", "glsl", "frag", "txt"])], ..blank },
            Pick::AiRoot => desk::Ask { title: tr("Choose project folder").into(), folder: true, ..blank },
            Pick::Folder => desk::Ask { title: tr("Choose a folder").into(), folder: true, ..blank },
        };
        let (tx, wake, generation) = (self.tx.clone(), self.st.wake.clone(), self.generation);
        std::thread::spawn(move || { let v = desk::choose(&ask); let _ = tx.send(News::Picked(generation, what, v)); wake(); });
    }
    /// Finds out in the background what these files are, one after the other so that they keep their order.
    pub fn bring(&mut self, files: Vec<PathBuf>, goal: Goal) {
        let mut v = import::gather(&files);
        let projects: Vec<_> = v.iter().filter(|p| import::ext(p) == store::EXT).cloned().collect();
        if projects.len() > 1 { self.say(tr("Open one project at a time"), true); return; }
        if let Some(p) = projects.into_iter().next() { v.retain(|f| *f != p); self.next(After::Open(p, v)); return; }
        let captions: Vec<_> = v.iter().filter(|p| matches!(import::ext(p).as_str(), "srt" | "vtt")).cloned().collect();
        v.retain(|p| !captions.contains(p));
        for p in captions { if self.open.is_some() { self.read_lines(&p); } }
        if v.is_empty() { return; }
        self.set.picked = v[0].parent().map(Into::into).or(self.set.picked.take());
        self.busy += 1;
        let (tx, wake, generation, cancelled) = (self.tx.clone(), self.st.wake.clone(), self.generation,self.import_cancel.clone());
        std::thread::spawn(move || {
            let mut goal = goal;
            for f in v { if cancelled.load(std::sync::atomic::Ordering::Relaxed){break;} let r = import::find(&f).map_err(|e| (f, e)); let long = r.as_ref().map_or(0, |x| if x.media.endless() { 4 * SEC } else { x.media.long }); let _ = tx.send(News::Found(generation, r, goal)); if let Goal::Lay(t, _) = &mut goal { *t += long; } wake(); }
            let _ = tx.send(News::Read(generation));
            wake();
        });
    }
    fn pulling(&self) -> bool { self.open.is_some() && (self.look.busy() || self.line.busy()) }
    fn news(&mut self) {
        if diary::faults() > 0 { self.fail(tr("Something went wrong inside. Your work is still here; save it, and start again if something hangs.")); }
        // What comes in while something is being dragged waits for the hand to let go, or the drag would wipe it out.
        if self.pulling() { return; }
        while let Ok(n) = self.rx.try_recv() {
            match n {
                News::Said(s) => { self.front = true; if let Some(f) = s.strip_prefix("take ") { self.dropped(vec![f.into()], None); } }
                News::Worked(generation, id, then) if generation == self.generation => { self.works.retain(|w| w.id() != id); if let Some(f) = then && self.open.is_some() { f(self); } }
                News::Read(generation) if generation == self.generation => self.busy = self.busy.saturating_sub(1),
                News::Found(generation, Err((f, e)), _) if generation == self.generation => self.fail(format!("{}: {}", f.file_name().unwrap_or_default().to_string_lossy(), i18n::find(&e))),
                News::Found(generation, Ok(f), g) if generation == self.generation => { if self.open.is_some() { let first = self.p().end() == 0; self.arrived(f, g); if first && self.p().end() > 0 { self.line.fit = true; } } }
                News::Picked(generation, what, v) if generation == self.generation => {
                    self.picking = false;
                    let Some(first) = v.first().cloned() else { if matches!(what, Pick::SaveAs) { self.after = None; } continue };
                    match what {
                        Pick::Media(g) => self.bring(v, g),
                        Pick::Open => { self.next(After::Open(first, vec![])); }
                        Pick::SaveAs => { let good = self.save_to(&first); if let Some(a) = self.after.take() && good { self.then(a); } }
                        Pick::Export => if let Some(Dialog::Export(e)) = &mut self.dialog { self.set.folder = first.parent().map(Into::into); e.order.path = first; e.replace=None; },
                        Pick::Shader(c, f) => match std::fs::read_to_string(&first) { Ok(s) => { if let Err(e) = outtake_render::shader::check(&s) { self.say(format!("{} {e}", tr("This shader has a mistake:")), true); } code::put(self, c, f, &s); } Err(e) => self.say(e.to_string(), true) },
                        Pick::Lut(c, f) => { let s = first.to_string_lossy().to_string(); self.edit(tr("LUT file"), c, None, |c| if let Some(f) = c.fx.iter_mut().find(|x| x.id == f) { f.text = s }); }
                        Pick::Speech => self.adopt(first),
                        Pick::Lines => self.save_lines(&first),
                        Pick::Folder => self.set.folder = Some(first),
                        Pick::AiRoot => if let Some(Dialog::Ai(s)) = &mut self.dialog { s.select_root(first); },
                    }
                }
                // Old import/helper/picker results may arrive after a project change.
                _ => {}
            }
        }
    }
    fn arrived(&mut self, f: import::Found, g: Goal) {
        if let Some(t) = import::take(&f.media) { let marks = t.marks.len(); let _ = marks; }
        let first = self.p().clips().next().is_none();
        if let Goal::Mend(id) = g {
            let p = self.p();
            let Some(old) = p.media(id) else { return };
            if old.kind != f.media.kind || p.clips().filter(|c| c.what.media() == Some(id)).any(|c| {
                let wrong_stream = matches!(c.what, What::Sound { stream, .. } if !f.media.sounds.iter().any(|s| s.stream == stream));
                let wrong_duration = c.what.runs() && c.from.saturating_add(c.span()) > f.media.long.saturating_add(p.fps.one());
                wrong_stream || wrong_duration || matches!(c.what, What::Keys { .. }) && f.media.take.is_none()
            }) { self.say(tr("Replacement media does not match the clips using it"), true); return; }
        }
        let shape = (f.media.kind == MediaKind::Film && first && matches!(g, Goal::Lay(..))).then(|| (f.media.w, f.media.h, f.media.fps));
        let sel = self.change(tr("Add files"), Some(77), |p| {
            if let Goal::Mend(id) = g { if let Some(m) = p.media_mut(id) { *m = Media { id, ..f.media.clone() }; } return vec![]; }
            // The first film decides the shape, if it lies the same way as the project.
            if let Some((w, h, fps)) = shape && w > 0 && h > 0 && (w > h) == (p.w > p.h) { let k = (2160.0 / w.min(h) as f32).min(1.0); (p.w, p.h) = (((w as f32 * k) as u32).max(16) & !1, ((h as f32 * k) as u32).max(16) & !1); if let Some(f) = fps { p.fps = Fps::near(f.f().clamp(23.0, 60.0)); } }
            let id = p.add_media(f.media.clone());
            if let Goal::Fill(c) = g { return if crate::plans::fill(p, c, id) { vec![c] } else { vec![] }; }
            if let Goal::Lay(t, on) = g && let Some(c) = hole_at(p, t, on) && crate::plans::fill(p, c, id) { return vec![c]; }
            let cam = f.camera.clone().map(|c| p.add_media(c));
            if let Goal::Lay(t, on) = g { let v = lay_media(p, id, t, on); if let Some(c) = cam { lay_camera(p, c, &v); } v } else { vec![] }
        });
        if !sel.is_empty() { self.sel = sel; self.spot = Spot::None; }
        if let Goal::Mend(id) = g { self.invalidate_media(id); }
        self.takes();
    }
    fn invalidate_media(&mut self, id: Id) {
        if self.light.as_ref().is_some_and(|(m, _)| *m == id) { if let Some((_, job)) = self.light.take() { job.stop(); self.retired_jobs.push(job); } }
        self.lights.retain(|m| *m != id);
        self.feed.forget(id); self.strips.forget(id); self.tiles.strip.forget(id);
        self.jumped = true;
    }
    fn media_changes(&mut self, old: &Project) {
        let p = self.p().clone();
        for m in &old.media { if p.media(m.id).is_none_or(|n| n.as_ref() != m.as_ref()) { self.invalidate_media(m.id); } }
        self.takes();
    }
    /// The notes that belong to recordings.
    fn takes(&mut self) { let p = self.p().clone();
        for m in &p.media { if m.kind == MediaKind::Film && !self.feed.light.contains_key(&m.id) && let Some(f) = export::light_path(m) { if f.exists() { self.feed.light.insert(m.id, f); } else if self.set.light && export::wants_light(m) && !self.lights.contains(&m.id) { self.lights.push(m.id); } } }
        for m in &p.media { if m.take.is_some() && !self.feed.takes.contains_key(&m.id) && let Some(t) = import::take(m) { self.feed.takes.insert(m.id, Arc::new(t)); } } }
    pub fn start(&mut self, w: u32, h: u32) { let p = Arc::new(Project::new(tr("Untitled"), w, h, Fps::new(60))); self.begin(p.clone(), None, p); }
    pub fn plan(&mut self, n: usize) { match crate::plans::make(n) { Some(p) => { let p = Arc::new(p); self.begin(p.clone(), None, p); self.tab = Some(Tab::Media); } None => self.say(tr("The example could not be written to the disk"), true) } }
    /// The finished example, as a project of its own.
    pub fn sample(&mut self) {
        match crate::sample::make() { Some(p) => { let p = Arc::new(p); self.begin(p.clone(), None, p); self.tab = Some(Tab::Effects); self.play(1.0); } None => self.say(tr("The example could not be written to the disk"), true) }
    }
    fn begin(&mut self, p: Arc<Project>, path: Option<PathBuf>, saved: Arc<Project>) {
        self.generation = self.generation.wrapping_add(1); self.import_cancel.store(true,std::sync::atomic::Ordering::Relaxed); self.import_cancel=Arc::new(std::sync::atomic::AtomicBool::new(false)); self.busy = 0; self.picking = false; self.after = None;
        self.player.stop();
        self.t = 0;
        self.sel.clear();
        (self.spot, self.aim) = (Spot::None, None);
        self.keys.clear();
        if let Some((_, j)) = self.light.take() { j.stop(); self.retired_jobs.push(j); }
        self.lights.clear();
        self.works.clear();
        (self.follow, self.mask, self.pen) = (None, None, None);
        let w = self.st.wake.clone();
        self.feed = Feed::new(self.st.gpu.clone(), move || w());
        self.feed.card = self.set.card;
        let w = self.st.wake.clone();
        self.strips = Strips::new(move || w());
        self.tiles.strip = Default::default();
        let saved_disk = path.as_deref().and_then(store::fingerprint);
        self.open = Some(Open { p, path, saved, saved_disk, undo: vec![], redo: vec![] });
        self.line = timeline::Line::default();
        self.takes();
        self.jumped = true;
    }
    pub fn load(&mut self, path: &Path) -> bool {
        match store::open_checked(path) {
            Ok((p, disk)) => { let p = Arc::new(p); store::all_good(); self.aside_p = None; store::remember(&p, path); self.begin(p.clone(), Some(path.into()), p); if let Some(o) = &mut self.open { o.saved_disk = Some(disk); } let gone = self.p().media.iter().filter(|m| !Path::new(&m.path).exists()).count(); if gone > 0 { self.say(format!("{} {gone}", tr("Files that are missing, shown under Media:")), true); } true }
            Err(e) => { self.fail(i18n::find(&e).to_string()); false }
        }
    }
    pub fn recover(&mut self, n: usize) { let s = self.lost.remove(n); let old = Arc::new(Project::new("", 16, 16, Fps::new(60))); let p = Arc::new(s.project); let kept=store::put_aside(&p, s.path.as_deref()); self.begin(p, s.path, old); if kept {let _=std::fs::remove_file(s.file);}else{self.say(tr("The original recovery file has been retained"),true);} }
    pub fn save(&mut self) { match self.open.as_ref().and_then(|o| o.path.clone()) { Some(p) => { let good = self.save_to(&p); if let Some(a) = self.after.take() && good { self.then(a); } } None => self.pick(Pick::SaveAs) } }
    fn save_to(&mut self, path: &Path) -> bool {
        let Some(o) = &mut self.open else { return true };
        let mut candidate=o.p.clone();
        if o.path.as_deref() != Some(path) && let Some(n) = path.file_stem() { Arc::make_mut(&mut candidate).name = n.to_string_lossy().into(); }
        let expected = (o.path.as_deref() == Some(path)).then_some(o.saved_disk);
        match store::save_checked(&candidate, path, expected) {
            Ok(disk) => { o.p=candidate; o.saved_disk = Some(disk); o.saved = o.p.clone(); o.path = Some(path.into()); store::all_good(); self.aside_p = None; store::remember(&o.p, path); let f = store::face(path); self.portrait(&f); self.say(tr("Saved"), false); true }
            Err(e) => { self.fail(format!("{} {}", tr("It could not be saved:"), if store::full(&e) { tr("The disk is full") } else { &e })); false }
        }
    }
    /// The picture for the first screen.
    fn portrait(&mut self, to: &Path) {
        let p = self.p().clone();
        let (w, h) = if p.w >= p.h { (320, (320 * p.h / p.w).max(2)) } else { ((320 * p.w / p.h).max(2), 320) };
        let g = self.st.gpu.clone();
        let out = g.texture(w, h, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let s = self.comp.paint(&p, self.t, w, h, &mut self.feed);
        self.comp.show(&s, &out.create_view(&Default::default()), w, h, false);
        let _ = export::picture(to, w, h, &g.read(&out));
        self.tiles.faces.remove(to);
    }
    pub fn next(&mut self, a: After) { if a==After::Quit && self.jobs.iter().any(|j|!j.progress.stop.load(std::sync::atomic::Ordering::Relaxed)){self.dialog=Some(Dialog::QuitExport);return;} if self.dirty() { self.dialog = Some(Dialog::Unsaved(a)); } else { self.then(a); } }
    pub fn save_then(&mut self, a: After) { self.after = Some(a); self.save(); }
    pub fn then(&mut self, a: After) {
        if let After::Open(path, files) = &a { if self.load(path) && !files.is_empty() { self.bring(files.clone(), Goal::Keep); } return; }
        store::all_good();
        self.aside_p = None;
        match a {
            After::Quit => self.quit = true,
            After::Home => { self.player.stop(); self.open = None; self.generation = self.generation.wrapping_add(1); self.import_cancel.store(true,std::sync::atomic::Ordering::Relaxed); self.import_cancel=Arc::new(std::sync::atomic::AtomicBool::new(false)); self.busy = 0; self.picking = false; self.works.clear(); if let Some((_,j))=self.light.take(){j.stop();self.retired_jobs.push(j);} self.recents = store::recents(); self.lost = store::lost(); }
            After::New(w, h) => self.start(w, h),
            After::Open(..) => unreachable!()
        }
    }
    pub fn ask_export(&mut self) { if !self.jobs.is_empty() { self.say(tr("Finish the current export first"), true); return; } if self.p().end() == 0 { self.say(tr("There is nothing on the timeline yet"), false); return; } if self.player.playing() { self.player.stop(); } self.dialog = Some(Dialog::Export(Box::new(dialogs::Export::new(self)))); }
    pub fn record(&mut self) {
        self.player.stop();
        let Ok(me) = std::env::current_exe() else { return };
        if std::process::Command::new(me).arg("--record").spawn().is_err() { self.say(tr("The recorder could not be started"), true); }
    }

    // ---- keys ----

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        // A key in the middle of a drag would change what the drag is measured from.
        if typing || self.dialog.is_some() || self.pulling() { return; }
        // What was held at that very press counts, not what is held now: a quick hand has let go already.
        let keys: Vec<_> = ctx.input(|i| i.events.iter().filter_map(|e| match e { egui::Event::Key { key, pressed: true, repeat, modifiers, .. } => Some((*key, *repeat, *modifiers)), _ => None }).collect());
        for (k, again, m) in keys {
            if m.ctrl {
                match (k, m.shift) {
                    (Key::Comma, _) => self.dialog = Some(Dialog::Settings),
                    (Key::Q | Key::W, _) => self.next(After::Quit),
                    (Key::O, _) => self.pick(Pick::Open),
                    (Key::N, _) => if self.open.is_some() { self.dialog = Some(Dialog::New) } else { self.start(1920, 1080) },
                    _ if self.open.is_none() => {}
                    (Key::Z, false) => self.undo(), (Key::Z, true) | (Key::Y, _) => self.redo(),
                    (Key::S, false) => self.save(), (Key::S, true) => self.pick(Pick::SaveAs),
                    (Key::I, _) => self.pick(Pick::Media(Goal::Keep)),
                    (Key::E, _) => self.ask_export(),
                    (Key::R, _) => self.record(),
                    (Key::A, _) => { self.sel = self.p().clips().map(|c| c.id).collect(); self.spot = Spot::None; }
                    (Key::C, _) => self.copy(), (Key::X, _) => { self.copy(); self.delete(false) }
                    (Key::V, false) => self.paste(), (Key::V, true) => self.paste_look(),
                    (Key::D, _) => self.double(),
                    (Key::B | Key::K, _) => self.split(),
                    (Key::L, _) => self.link(),
                    (Key::Equals | Key::Plus, _) => self.line.zoom_by(1.4), (Key::Minus, _) => self.line.zoom_by(1.0 / 1.4), (Key::Num0, _) => self.line.fit = true,
                    _ => {}
                }
                continue;
            }
            if k == Key::F1 { self.dialog = Some(Dialog::Keys); continue; }
            if self.open.is_none() { continue; }
            match k {
                Key::Space if !again => self.play(1.0),
                Key::K => if self.player.playing() { let r = self.player.rate(); self.play(r) },
                Key::L if !again => { let r = self.player.rate(); self.play(if r >= 4.0 { 8.0 } else if r > 0.0 { r * 2.0 } else { 1.0 }) }
                Key::J if !again => { let r = self.player.rate(); self.play(if r <= -4.0 { -8.0 } else if r < 0.0 { r * 2.0 } else { -1.0 }) }
                Key::S if !again => self.split(),
                Key::Q if !again => self.trim_to(true), Key::W if !again => self.trim_to(false),
                Key::M if !again => self.mark(),
                Key::N if !again => { self.set.snap = !self.set.snap; let s = if self.set.snap { tr("Snapping on") } else { tr("Snapping off") }; self.say(s, false); }
                Key::Delete | Key::Backspace => self.delete(m.shift),
                Key::ArrowLeft => self.step(if m.shift { -10 } else { -1 }), Key::ArrowRight => self.step(if m.shift { 10 } else { 1 }),
                Key::ArrowUp => self.hop(false), Key::ArrowDown => self.hop(true),
                Key::Home => self.go(0), Key::End => { let e = self.p().end(); self.go(e) }
                Key::Tab if !again => self.zen = !self.zen,
                Key::F if !again => self.look.full = !self.look.full,
                Key::T if !again => { let x = library::styles()[0].1(); self.add_text(x); }
                Key::Equals | Key::Plus => self.line.zoom_by(1.4), Key::Minus => self.line.zoom_by(1.0 / 1.4),
                Key::V if !again => { let ids = self.sel.clone(); self.change(tr("Show or hide"), None, |p| for i in ids { if let Some(c) = p.clip_mut(i) { c.on = !c.on } }) }
                Key::Escape => { if self.look.full { self.look.full = false } else if self.carry.is_some() { self.carry = None } else if self.follow.take().is_some() || self.pen.take().is_some() || self.mask.take().is_some() {} else if !self.keys.is_empty() { self.keys.clear() } else { self.sel.clear(); self.spot = Spot::None; } }
                _ => {}
            }
        }
    }
    /// Ties clips together or lets them go.
    pub fn link(&mut self) { let ids = self.sel.clone(); if ids.is_empty() { return; } let tied = self.p().clips().any(|c| ids.contains(&c.id) && c.link != 0); self.change(if tied { tr("Unlink") } else { tr("Link") }, None, |p| { let n = if tied { 0 } else { p.id() }; for i in ids { if let Some(c) = p.clip_mut(i) { c.link = n } } }); }
    pub fn add_text(&mut self, x: Text) { let t = self.t; let id = self.lay(tr("Text"), |p| { let id = p.id(); Clip::new(id, What::Text(Arc::new(x)), t, 3 * SEC) }, None); let _ = id; self.focus_text = true; }
}
/// A file on the timeline. A tall picture in a wide project, or the other way round, fills it.
/// The free place at this time on this track.
fn hole_at(p: &Project, t: T, on: Option<Id>) -> Option<Id> { let k = p.track(on?)?; k.at(t).map(|i| &k.clips[i]).filter(|c| crate::plans::is_hole(p, c)).map(|c| c.id) }
pub fn lay_media(p: &mut Project, id: Id, t: T, on: Option<Id>) -> Vec<Id> {
    let v = p.add_file(id, t, on, None);
    if let Some(m) = p.media(id).cloned() && m.kind == MediaKind::Film && m.w > 0 { let (a, b) = (m.w as f32 / m.h as f32, p.w as f32 / p.h as f32); let k = (a / b).max(b / a); if k > 1.02 && k < 1.5 && let Some(c) = p.clip_mut(v[0]) { c.place.size = k.into(); } }
    // Marks that were set while recording.
    if let Some(t0) = import::take(p.media(id).unwrap()) { let long = p.media(id).unwrap().long; for m in t0.marks { let at = from_us(m); if at < long { p.marks.push(Mark { t: t + at, name: String::new(), color: 1 }); } } p.marks.sort_by_key(|m| m.t); p.marks.dedup_by_key(|m| m.t); }
    v
}
/// The camera sits small in a corner, above the film it belongs to.
fn lay_camera(p: &mut Project, cam: Id, with: &[Id]) {
    let Some(c) = with.first().and_then(|i| p.clip(*i)).cloned() else { return };
    let above = p.pictures.iter().position(|t| t.clips.iter().any(|x| x.id == c.id)).map_or(0, |i| i + 1);
    if above >= p.pictures.len() { p.add_track(false, usize::MAX); }
    let on = p.pictures[above].id;
    let id = p.id();
    let long = c.long.min(p.media(cam).map_or(c.long, |m| m.long));
    let mut n = Clip::new(id, What::Film { media: cam }, c.at, long);
    n.link = c.link;
    n.place.size = 0.28.into();
    n.place.round = 0.18.into();
    let wide = p.w as f32 / p.h as f32;
    n.place.x = (wide * 0.5 - wide * 0.14 - 0.03).into();
    n.place.y = (0.5 - 0.14 - 0.03).into();
    p.lay(n, Some(on));
}

impl Face for Editor {
    fn think(&mut self, win: &mut Win) { self.news(); if std::mem::take(&mut self.front) { win.front = true; } }
    fn show(&mut self, ui: &mut egui::Ui, win: &mut Win) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        self.held = ctx.input(|i| i.pointer.any_down());
        self.news();
        self.shortcuts(&ctx);
        if self.open.is_some() { self.follow(); }
        self.tiles.begin(&ctx, &mut self.strips);
        if self.open.is_none() {
            let r = Rect::from_min_size(full.min, vec2(full.width(), bar::HIGH));
            let mut u = ui.new_child(egui::UiBuilder::new().id_salt("bar").max_rect(r));
            bar::show(&mut u, self, win);
            let k = motion::enter(&ctx, Eid::unique("home"), 0.0, 0.3);
            let mut u = ui.new_child(egui::UiBuilder::new().id_salt("home").max_rect(Rect::from_min_max(pos2(full.left(), r.bottom()), full.max)));
            u.set_opacity(k);
            home::show(&mut u, self);
        } else { self.desk(ui, win, full); }
        if let Some(at) = win.dropping { self.drop_hint(&ctx, full, at); } else { self.line.drop = None; }
        library::ghost(&ctx, self);
        code::show(&ctx, self, full);
        self.toast(&ctx, full);
        dialogs::show(&ctx, self, full);
        win.modal_focus = self.dialog.is_some();
        self.finished();
        // Persist completed user interactions immediately, without writing on every drag frame.
        if !self.held { self.persist_settings(false); }
        if !ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) { self.look.free(); self.line.free(); }
        if !win.maximized && !win.full { ctx.layer_painter(egui::LayerId::new(Order::Foreground, Eid::unique("edge"))).rect_stroke(full, 12.0, egui::Stroke::new(1.0, LINE.lerp_to_gamma(egui::Color32::WHITE, 0.08)), egui::StrokeKind::Inside); }
        if self.player.playing() { let f = self.p().fps; let t = self.t; let left = (f.time(f.frame(t) + 1) - t) as f64 / SEC as f64 / self.player.rate().abs().max(0.1); ctx.request_repaint_after(Duration::from_secs_f64(left.clamp(0.001, 0.05))); }
        self.jumped = false;
    }
    fn tick(&mut self) -> Option<Duration> {
        self.player.rest();
        let _ = self.st.gpu.device.poll(wgpu::PollType::Poll);
        if !self.held { self.persist_settings(false); }
        // Unsaved work is put aside a few seconds after a change.
        if self.aside.elapsed().as_secs() >= 4 && self.dirty() { self.aside = Instant::now(); let o = self.open.as_ref().unwrap(); if self.aside_p.as_ref().is_none_or(|p| !Arc::ptr_eq(p, &o.p)) { let kept = store::put_aside(&o.p, o.path.as_deref()); self.aside_p = Some(o.p.clone()); if !kept && self.kept { self.fail(tr("Your unsaved work can't be kept safe right now: the disk is full or can't be written.")); } self.kept = kept; } }
        Some(Duration::from_millis(if self.dirty() || self.set != self.saved_set { 1500 } else { 8000 }))
    }
    fn dropped(&mut self, files: Vec<PathBuf>, at: Option<Pos2>) {
        if self.open.is_none() { if files.iter().any(|f| import::ext(f) == store::EXT) { self.bring(files, Goal::Keep); return; } self.start(1920, 1080); self.bring(files, Goal::Lay(0, None)); return; }
        let goal = at.and_then(|p| self.line.place(p)).map_or(if self.p().clips().next().is_none() { Goal::Lay(0, None) } else { Goal::Keep }, |(t, on)| Goal::Lay(t, on));
        self.bring(files, goal);
    }
    fn close(&mut self) -> bool { self.next(After::Quit); self.quit }
    fn done(&self) -> bool { self.quit }
    fn rescue(&mut self) { if self.dirty() && let Some(o) = &self.open { store::put_aside(&o.p, o.path.as_deref()); } }
    fn bye(&mut self, size: egui::Vec2, maximized: bool) { self.player.stop(); if !maximized { self.set.window = Some([size.x, size.y]); } self.set.maximized = maximized; self.persist_settings(true); if !self.dirty() { store::all_good(); } for j in &self.jobs { j.stop(); } for j in &mut self.jobs { let _ = j.join(); } for j in &mut self.retired_jobs { j.stop(); let _=j.join(); } if let Some((_, mut j)) = self.light.take() { j.stop(); let _ = j.join(); } }
    fn zoom(&self) -> f32 { if self.set.large { 1.2 } else { 1.0 } }
}

pub const SIDE: f32 = 296.0;
impl Editor {
    fn desk(&mut self, ui: &mut egui::Ui, win: &mut Win, full: Rect) {
        let ctx = ui.ctx().clone();
        if self.look.full { let mut u = ui.new_child(egui::UiBuilder::new().id_salt("preview").max_rect(full)); preview::show(&mut u, self, full, true); return; }
        let show = !self.zen;
        let k = motion::ease(&ctx, Eid::unique("zen"), show, 0.22);
        let top = Rect::from_min_size(full.min, vec2(full.width(), bar::HIGH));
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("bar").max_rect(top));
        bar::show(&mut u, self, win);
        let rest = Rect::from_min_max(pos2(full.left(), top.bottom()), full.max);
        // The timeline keeps a sensible share of the window.
        let high = self.set.timeline.clamp(150.0, (rest.height() - 220.0).max(150.0));
        let line = Rect::from_min_max(pos2(rest.left(), rest.bottom() - high), rest.max);
        let work = Rect::from_min_max(rest.min, pos2(rest.right(), line.top()));
        // Keep a usable preview when a wide library preference is carried into a smaller window.
        let lib_limit = (full.width() - SIDE - library::RAIL - 320.0).clamp(232.0, 520.0);
        let lib_width = self.set.library.min(lib_limit);
        let left = (library::RAIL + if self.tab.is_some() { lib_width } else { 0.0 }) * k;
        let lib_open = motion::ease(&ctx, Eid::unique("lib"), self.tab.is_some(), 0.2);
        let left = if self.tab.is_some() { library::RAIL * k + (left - library::RAIL * k) * lib_open } else { library::RAIL * k + lib_width * lib_open * k };
        let right = SIDE * k;
        let mid = Rect::from_min_max(pos2(work.left() + left, work.top()), pos2(work.right() - right, work.bottom()));
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("preview").max_rect(mid));
        preview::show(&mut u, self, mid, false);
        if k > 0.0 {
            let mut u = ui.new_child(egui::UiBuilder::new().id_salt("library").max_rect(Rect::from_min_max(work.min, pos2(mid.left(), work.bottom()))));
            library::show(&mut u, self, lib_open, lib_width);
            let r = Rect::from_min_max(pos2(mid.right(), work.top()), pos2(mid.right() + SIDE, work.bottom()));
            let mut u = ui.new_child(egui::UiBuilder::new().id_salt("inspect").max_rect(r));
            u.set_clip_rect(r.intersect(full));
            inspect::show(&mut u, self);
        }
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt("timeline").max_rect(line));
        timeline::show(&mut u, self, line);
        // The border between them can be pulled.
        let g = ui.interact(Rect::from_min_max(pos2(line.left(), line.top() - 3.0), pos2(line.right(), line.top() + 4.0)), Eid::unique("grip"), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeVertical);
        if g.dragged() { self.set.timeline = (high - g.drag_delta().y).clamp(150.0, (rest.height() - 220.0).max(150.0)); }
        if self.tab.is_some() && k > 0.9 { let g = ui.interact(Rect::from_min_max(pos2(mid.left() - 3.0, work.top()), pos2(mid.left() + 3.0, work.bottom())), Eid::unique("grip2"), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal); if g.dragged() { self.set.library = (lib_width + g.drag_delta().x).clamp(232.0, lib_limit); } }
    }
    fn drop_hint(&mut self, ctx: &egui::Context, full: Rect, at: Pos2) {
        self.line.drop = if self.open.is_some() { self.line.place(at) } else { None };
        if self.line.drop.is_some() { ctx.request_repaint(); return; }
        let k = motion::enter(ctx, Eid::unique("drop"), 0.0, 0.15);
        let p = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Eid::unique("drop")));
        p.rect_filled(full, 12.0, egui::Color32::from_black_alpha((130.0 * k) as u8));
        p.rect_stroke(full.shrink(14.0 + 8.0 * (1.0 - k)), 14.0, egui::Stroke::new(2.0, ON.gamma_multiply(k)), egui::StrokeKind::Inside);
        p.text(full.center(), Align2::CENTER_CENTER, if self.open.is_some() { tr("Drop to add it to your media") } else { tr("Drop to start a new project with it") }, bold(20.0), TEXT.gamma_multiply(k));
    }
    /// One light copy after the other, and none while a film is written.
    fn lighten(&mut self) {
        self.retired_jobs.retain_mut(|j|j.finished().is_none());
        if let Some((id, t)) = &mut self.light && let Some(r) = t.finished() {
            let (id, path) = (*id, t.order.path.clone());
            self.light = None;
            match r { Ok(()) => { self.feed.light.insert(id, path); } Err(e) if e == export::STOPPED => {} Err(e) => self.fail(format!("{} {}", tr("The light copy failed:"), i18n::find(&e))) }
        }
        if self.light.is_none() && self.jobs.is_empty() && self.retired_jobs.is_empty() && !self.lights.is_empty() && self.open.is_some() {
            let id = self.lights.remove(0);
            let w = self.st.wake.clone();
            if let Some(m) = self.p().media(id).cloned() && let Some(t) = export::Task::light(self.st.gpu.clone(), (*m).clone(), move || w()) { self.light = Some((id, t)); }
        }
    }
    fn finished(&mut self) {
        self.lighten();
        let mut out = vec![];
        self.jobs.retain_mut(|j| match j.finished() { None => true, Some(r) => { out.push((r, j.order.path.clone(), j.begun.elapsed())); false } });
        for (r, path, took) in out {
            match r {
                Ok(()) => { let s = took.as_secs(); self.toasts.push(Toast { text: format!("{} {} ({}:{:02})", path.file_name().unwrap_or_default().to_string_lossy(), tr("is ready"), s / 60, s % 60), bad: false, since: Instant::now(), open: Some(path), fault: false }); }
                Err(e) if e == export::STOPPED => self.say(tr("Export stopped"), false),
                Err(e) => self.fail(format!("{} {}", tr("The export failed:"), i18n::find(&e))),
            }
        }
    }
    fn toast(&mut self, ctx: &egui::Context, full: Rect) {
        let mut y = full.bottom() - if self.open.is_some() && !self.look.full { self.set.timeline.min(full.height() - 260.0) + 60.0 } else { 26.0 };
        let mut gone = None;
        let n = self.toasts.len();
        for i in (0..n).rev() {
            let t = &self.toasts[i];
            let long = if t.open.is_some() || t.fault { 14.0 } else if t.bad { 7.0 } else { 2.6 };
            let age = t.since.elapsed().as_secs_f32();
            if age > long { gone = Some(i); continue; }
            let k = (age / 0.18).min(1.0).min((long - age) / 0.25);
            let k = motion::soft(k);
            if k < 1.0 { ctx.request_repaint(); } else { ctx.request_repaint_after(Duration::from_secs_f32((long - 0.25 - age).max(0.01))); }
            let r = egui::Area::new(Eid::unique(("toast", t.text.clone()))).order(Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(pos2(full.center().x, y + 14.0 * (1.0 - k))).show(ctx, |ui| {
                ui.set_opacity(k);
                egui::Frame::new().fill(RAISED).corner_radius(18).stroke(egui::Stroke::new(1.0, HOVER)).shadow(shadow()).inner_margin(egui::Margin::symmetric(16, 9)).show(ui, |ui| ui.horizontal(|ui| {
                    let (d, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
                    use crate::ui::icons::*;
                    if t.bad { WARNING.paint(ui.painter(), d.center(), 16.0, false, WARN); } else { CHECK.paint(ui.painter(), d.center(), 16.0, false, GOOD); }
                    ui.add(egui::Label::new(egui::RichText::new(&t.text).font(font(13.0))).extend());
                    let mut hit = false;
                    if let Some(p) = &t.open { ui.add_space(4.0); if small(ui, PLAY, false, tr("Watch it")).clicked() { desk::open(p); hit = true; } if small(ui, FOLDER, false, tr("Show the folder")).clicked() { desk::reveal(p); hit = true; } }
                    if t.fault { ui.add_space(4.0); if small(ui, COPY, false, tr("Copy the details, to send them to whoever can help")).clicked() { ui.ctx().copy_text(diary::report()); hit = true; } if small(ui, X, false, tr("Close")).clicked() { hit = true; } }
                    hit
                }).inner).inner
            });
            if r.inner { gone = Some(i); }
            y -= r.response.rect.height() + 8.0;
        }
        if let Some(i) = gone { self.toasts.remove(i); }
    }
}
/// For trying out what happens then: OUTTAKE_FAULT=helper or gone.
fn tests_of_faults(st: &Stage) {
    let Ok(v) = std::env::var("OUTTAKE_FAULT") else { return };
    let (g, w) = (st.gpu.clone(), st.wake.clone());
    std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(if v == "gone" { 17 } else { 3 })); if v == "gone" { g.gone.store(true, std::sync::atomic::Ordering::Relaxed); w(); } else { panic!("only a try") } });
}
pub fn title_of() -> &'static str { brand::NAME }
/// Numbers for things that count as the same change while they are pulled.
pub fn key(x: impl std::hash::Hash) -> u64 { use std::hash::Hasher; let mut h = std::hash::DefaultHasher::new(); x.hash(&mut h); h.finish() }
pub type Map<K, V> = HashMap<K, V>;
