//! A project: what is on the timeline and how it looks. Everything is shared until it is changed,
//! so keeping a hundred earlier states for undo costs next to nothing.
use crate::{Anim, Fps, SEC, T, fx, moves::{By, Move}, us};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub type Id = u64;
/// Raised when older versions could not read a project any more.
pub const VERSION: u32 = 1;

fn yes() -> bool { true }
fn is_true(b: &bool) -> bool { *b }
fn no(b: &bool) -> bool { !*b }
fn one() -> Anim { Anim::new(1.0) }
fn is_one(a: &Anim) -> bool { !a.moves() && a.v == 1.0 }
fn is_zero(a: &Anim) -> bool { !a.moves() && a.v == 0.0 }
fn zero_t(t: &T) -> bool { *t == 0 }
fn plain<X: Default + PartialEq>(x: &X) -> bool { *x == X::default() }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub version: u32, pub name: String, pub w: u32, pub h: u32, pub fps: Fps,
    #[serde(default, skip_serializing_if = "plain")] pub back: [f32; 3],
    pub media: Vec<Arc<Media>>,
    /// From the bottom up: later ones cover earlier ones.
    pub pictures: Vec<Arc<Track>>,
    /// From the top down.
    pub sounds: Vec<Arc<Track>>,
    #[serde(default)] pub marks: Vec<Mark>,
    pub next: Id,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Mark { pub t: T, #[serde(default)] pub name: String, #[serde(default)] pub color: u8 }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum MediaKind { Film, Sound, Image, /// A drawing made of lines, sharp at any size.
    Vector }
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Media {
    pub id: Id, pub path: String, /// The way from the project's own folder, so a folder can be moved as a whole.
    #[serde(default, skip_serializing_if = "String::is_empty")] pub near: String,
    pub kind: MediaKind, pub long: T, #[serde(default)] pub w: u32, #[serde(default)] pub h: u32, #[serde(default)] pub turn: i32,
    #[serde(default)] pub fps: Option<Fps>, #[serde(default)] pub alpha: bool, /// Time between whole pictures; long ones profit from a light copy.
    #[serde(default)] pub gop: T, #[serde(default)] pub codec: String,
    #[serde(default)] pub sounds: Vec<Voice>, /// What was noted while recording: marks, clicks, keys.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub take: Option<String>,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[derive(Default)]
pub struct Voice { pub stream: usize, pub name: String }
impl Media {
    pub fn name(&self) -> &str { let n = self.path.rsplit(['/', '\\']).next().unwrap_or(&self.path); n.rsplit_once('.').map_or(n, |x| x.0) }
    pub fn endless(&self) -> bool { matches!(self.kind, MediaKind::Image | MediaKind::Vector) }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: Id, #[serde(default)] pub name: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")] pub on: bool, #[serde(default, skip_serializing_if = "no")] pub solo: bool, #[serde(default, skip_serializing_if = "no")] pub locked: bool,
    #[serde(default = "one", skip_serializing_if = "is_one")] pub gain: Anim, /// Gets quieter while somebody speaks on another track: 0 not at all, 1 silent.
    #[serde(default, skip_serializing_if = "plain")] pub duck: f32, /// This is where somebody speaks.
    #[serde(default, skip_serializing_if = "no")] pub speech: bool,
    pub clips: Vec<Arc<Clip>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Blend { #[default] Normal, Screen, Add, Multiply, Overlay, SoftLight, Lighten, Darken, Difference }
impl Blend {
    pub const ALL: [Blend; 9] = [Blend::Normal, Blend::Screen, Blend::Add, Blend::Multiply, Blend::Overlay, Blend::SoftLight, Blend::Lighten, Blend::Darken, Blend::Difference];
    pub fn name(self) -> &'static str { match self { Blend::Normal => "Normal", Blend::Screen => "Screen", Blend::Add => "Add light", Blend::Multiply => "Multiply", Blend::Overlay => "Overlay", Blend::SoftLight => "Soft light", Blend::Lighten => "Lighten", Blend::Darken => "Darken", Blend::Difference => "Difference" } }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum What {
    Film { media: Id }, /// One sound of a file, by its place in the file.
    Sound { media: Id, stream: usize }, Image { media: Id }, Text(Arc<Text>), Shape(Shape), /// Changes everything below it.
    Adjust, /// The keys and clicks of a recording, shown as they were pressed.
    Keys { media: Id, #[serde(default)] style: u8 },
}
impl What {
    pub fn media(&self) -> Option<Id> { match self { What::Film { media } | What::Sound { media, .. } | What::Image { media } | What::Keys { media, .. } => Some(*media), _ => None } }
    /// Runs along a file, so its place in the file matters.
    pub fn runs(&self) -> bool { matches!(self, What::Film { .. } | What::Sound { .. } | What::Keys { .. }) }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Figure { Box, Oval, Star, Heart, Arrow, Burst, Bubble, Ring, Line, Triangle }
impl Figure {
    pub const ALL: [Figure; 10] = [Figure::Box, Figure::Oval, Figure::Ring, Figure::Arrow, Figure::Line, Figure::Triangle, Figure::Star, Figure::Burst, Figure::Bubble, Figure::Heart];
    pub fn name(self) -> &'static str { match self { Figure::Box => "Box", Figure::Oval => "Circle", Figure::Star => "Star", Figure::Heart => "Heart", Figure::Arrow => "Arrow", Figure::Burst => "Burst", Figure::Bubble => "Bubble", Figure::Ring => "Ring", Figure::Line => "Line", Figure::Triangle => "Triangle" } }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Shape { pub figure: Figure, /// Heights of the picture.
    pub w: Anim, pub h: Anim, pub fill: [f32; 4], pub edge: f32, pub edge_color: [f32; 4], pub round: f32, #[serde(default)] pub fill2: Option<[f32; 4]> }
impl Shape { pub fn new(figure: Figure) -> Shape { let (w, h) = match figure { Figure::Box | Figure::Bubble => (0.6, 0.3), Figure::Arrow => (0.4, 0.2), Figure::Line => (0.5, 0.02), _ => (0.3, 0.3) }; Shape { figure, w: w.into(), h: h.into(), fill: [1.0, 0.83, 0.2, 1.0], edge: if figure == Figure::Ring { 0.012 } else { 0.0 }, edge_color: [0.08, 0.08, 0.09, 1.0], round: if figure == Figure::Bubble { 0.35 } else { 0.0 }, fill2: None } } }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Align { Left, #[default] Middle, Right }
/// A word with the time it is spoken, counted from the start of its clip.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Word { pub s: String, pub from: T, pub to: T }
/// How the word being spoken stands out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Spoken { #[default] None, Color, Box, Grow, /// Only the words so far.
    Reveal, /// Only this word, in the middle.
    Alone }
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Text {
    pub s: String, pub font: String, /// Height of a line against the height of the picture.
    pub size: f32, pub color: [f32; 4], #[serde(default)] pub color2: Option<[f32; 4]>,
    #[serde(default)] pub edge: f32, #[serde(default)] pub edge_color: [f32; 4],
    #[serde(default)] pub shadow: f32, #[serde(default)] pub shadow_color: [f32; 4], #[serde(default)] pub shadow_blur: f32,
    #[serde(default)] pub back: Option<[f32; 4]>, #[serde(default)] pub back_round: f32, #[serde(default)] pub back_pad: f32,
    #[serde(default)] pub align: Align, #[serde(default)] pub gap: f32, #[serde(default)] pub line: f32, #[serde(default)] pub caps: bool,
    /// Longest line against the width of the picture.
    #[serde(default)] pub width: f32,
    #[serde(default)] pub enter: Option<(Move, By, T)>, #[serde(default)] pub leave: Option<(Move, By, T)>,
    /// Keeps moving while it stands: 0 none, 1 wave, 2 wobble, 3 rainbow, 4 shake
    #[serde(default)] pub alive: u8,
    #[serde(default)] pub words: Vec<Word>, #[serde(default)] pub spoken: Spoken, #[serde(default)] pub spoken_color: [f32; 4],
}
impl Default for Text {
    fn default() -> Text { Text { s: String::new(), font: "Archivo Black".into(), size: 0.1, color: [1.0; 4], color2: None, edge: 0.0, edge_color: [0.0, 0.0, 0.0, 1.0], shadow: 0.0, shadow_color: [0.0, 0.0, 0.0, 0.6], shadow_blur: 0.0, back: None, back_round: 0.3, back_pad: 0.3, align: Align::Middle, gap: 0.0, line: 1.05, caps: false, width: 0.86, enter: None, leave: None, alive: 0, words: vec![], spoken: Spoken::None, spoken_color: [1.0, 0.83, 0.2, 1.0] } }
}

/// Where a clip stands in the picture. x and y count in heights of the picture from its middle.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Place {
    #[serde(default, skip_serializing_if = "is_zero")] pub x: Anim, #[serde(default, skip_serializing_if = "is_zero")] pub y: Anim,
    #[serde(default = "one", skip_serializing_if = "is_one")] pub size: Anim, #[serde(default = "one", skip_serializing_if = "is_one")] pub w: Anim, #[serde(default = "one", skip_serializing_if = "is_one")] pub h: Anim,
    #[serde(default, skip_serializing_if = "is_zero")] pub turn: Anim, #[serde(default = "one", skip_serializing_if = "is_one")] pub see: Anim,
    #[serde(default, skip_serializing_if = "is_zero")] pub left: Anim, #[serde(default, skip_serializing_if = "is_zero")] pub right: Anim, #[serde(default, skip_serializing_if = "is_zero")] pub top: Anim, #[serde(default, skip_serializing_if = "is_zero")] pub bottom: Anim,
    #[serde(default, skip_serializing_if = "is_zero")] pub round: Anim,
    /// The point it turns and grows around, from its middle, in its own size.
    #[serde(default, skip_serializing_if = "is_zero")] pub ax: Anim, #[serde(default, skip_serializing_if = "is_zero")] pub ay: Anim,
}
impl Default for Place { fn default() -> Place { let z = || Anim::new(0.0); Place { x: z(), y: z(), size: one(), w: one(), h: one(), turn: z(), see: one(), left: z(), right: z(), top: z(), bottom: z(), round: z(), ax: z(), ay: z() } } }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Fx { pub id: Id, pub kind: String, #[serde(default = "yes", skip_serializing_if = "is_true")] pub on: bool, #[serde(default)] pub p: Vec<Anim>, /// A file or a program, for the few that need one.
    #[serde(default, skip_serializing_if = "String::is_empty")] pub text: String }
impl Fx {
    pub fn new(id: Id, kind: &str) -> Fx { let d = fx::effect(kind).or(fx::sound_effect(kind)); Fx { id, kind: kind.into(), on: true, p: if kind == "shader" { fx::OWN_SET.map(Anim::new).to_vec() } else { d.map_or(vec![], |d| d.params.iter().map(|p| p.def.into()).collect()) }, text: if kind == "shader" { fx::OWN.into() } else { String::new() } } }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum MaskKind { Box, Oval, /// Everything on one side of a line.
    Half, Pen }
/// Shows only a part of a clip. Places count in heights of the picture from its middle.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Mask { pub id: Id, pub kind: MaskKind, pub x: Anim, pub y: Anim, pub w: Anim, pub h: Anim, pub turn: Anim, pub soft: Anim, #[serde(default)] pub round: Anim, #[serde(default)] pub not: bool, #[serde(default)] pub points: Vec<[f32; 2]>, /// Moves along with the clip.
    #[serde(default = "yes")] pub rides: bool }
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Cut { pub kind: String, pub long: T, #[serde(default)] pub p: Vec<f32> }
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tone { /// Decibels.
    #[serde(default, skip_serializing_if = "is_zero")] pub gain: Anim, #[serde(default, skip_serializing_if = "is_zero")] pub pan: Anim,
    #[serde(default, skip_serializing_if = "zero_t")] pub rise: T, #[serde(default, skip_serializing_if = "zero_t")] pub fall: T, #[serde(default, skip_serializing_if = "Vec::is_empty")] pub fx: Vec<Fx> }
impl Default for Tone { fn default() -> Tone { Tone { gain: 0.0.into(), pan: 0.0.into(), rise: 0, fall: 0, fx: vec![] } } }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub id: Id, pub at: T, pub long: T, pub what: What, #[serde(default, skip_serializing_if = "String::is_empty")] pub name: String, #[serde(default, skip_serializing_if = "plain")] pub color: u8,
    /// Clips with the same number are moved and cut together. 0 is alone.
    #[serde(default, skip_serializing_if = "plain")] pub link: Id,
    #[serde(default = "yes", skip_serializing_if = "is_true")] pub on: bool,
    /// Where in the file it starts.
    #[serde(default, skip_serializing_if = "zero_t")] pub from: T, #[serde(default = "one", skip_serializing_if = "is_one")] pub speed: Anim, #[serde(default, skip_serializing_if = "no")] pub back: bool, #[serde(default = "yes", skip_serializing_if = "is_true")] pub pitch: bool,
    #[serde(default, skip_serializing_if = "plain")] pub place: Place, #[serde(default, skip_serializing_if = "plain")] pub blend: Blend, /// Blur by its own movement.
    #[serde(default, skip_serializing_if = "plain")] pub smear: f32, /// Hard pixels when made larger, for pixel art.
    #[serde(default, skip_serializing_if = "no")] pub hard: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub fx: Vec<Fx>, #[serde(default, skip_serializing_if = "Vec::is_empty")] pub masks: Vec<Mask>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub enter: Option<(Move, T)>, #[serde(default, skip_serializing_if = "Option::is_none")] pub leave: Option<(Move, T)>,
    /// How it takes over from the clip right before it.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cut: Option<Cut>,
    #[serde(default, skip_serializing_if = "plain")] pub tone: Tone,
}
impl Clip {
    pub fn new(id: Id, what: What, at: T, long: T) -> Clip { Clip { id, at, long, what, name: String::new(), color: 0, link: 0, on: true, from: 0, speed: one(), back: false, pitch: true, place: Place::default(), blend: Blend::Normal, smear: 0.0, hard: false, fx: vec![], masks: vec![], enter: None, leave: None, cut: None, tone: Tone::default() } }
    pub fn end(&self) -> T { self.at + self.long }
    pub fn is_sound(&self) -> bool { matches!(self.what, What::Sound { .. }) }
    /// How much of the file it uses.
    pub fn span(&self) -> T { self.speed.sum(self.long).round() as T }
    /// The place in the file for a time counted from its start. Outside of the clip it goes on, for transitions.
    pub fn source(&self, t: T) -> T {
        let s = if t <= self.long { self.speed.sum(t) } else { self.speed.sum(self.long) + (t - self.long) as f64 * self.speed.at(self.long) as f64 };
        if self.back { self.from + self.span() - s.round() as T } else { self.from + s.round() as T }
    }
    pub fn source_us(&self, t: T) -> i64 { us(self.source(t)) }
}

/// Every number of a clip that can have keys, for the controls and the curves.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Prop { X, Y, Size, W, H, Turn, See, Left, Right, Top, Bottom, Round, Ax, Ay, Speed, Gain, Pan, ShapeW, ShapeH, Fx(Id, u8), Mask(Id, u8) }
impl Prop {
    pub const PLACE: [Prop; 14] = [Prop::X, Prop::Y, Prop::Size, Prop::W, Prop::H, Prop::Turn, Prop::See, Prop::Left, Prop::Right, Prop::Top, Prop::Bottom, Prop::Round, Prop::Ax, Prop::Ay];
}
impl Clip {
    pub fn anim(&self, p: Prop) -> Option<&Anim> {
        let l = &self.place;
        Some(match p {
            Prop::X => &l.x, Prop::Y => &l.y, Prop::Size => &l.size, Prop::W => &l.w, Prop::H => &l.h, Prop::Turn => &l.turn, Prop::See => &l.see, Prop::Left => &l.left, Prop::Right => &l.right, Prop::Top => &l.top, Prop::Bottom => &l.bottom, Prop::Round => &l.round, Prop::Ax => &l.ax, Prop::Ay => &l.ay,
            Prop::Speed => &self.speed, Prop::Gain => &self.tone.gain, Prop::Pan => &self.tone.pan,
            Prop::ShapeW => match &self.what { What::Shape(s) => &s.w, _ => return None }, Prop::ShapeH => match &self.what { What::Shape(s) => &s.h, _ => return None },
            Prop::Fx(id, n) => self.fx.iter().chain(&self.tone.fx).find(|f| f.id == id)?.p.get(n as usize)?,
            Prop::Mask(id, n) => { let m = self.masks.iter().find(|m| m.id == id)?; match n { 0 => &m.x, 1 => &m.y, 2 => &m.w, 3 => &m.h, 4 => &m.turn, 5 => &m.soft, _ => &m.round } }
        })
    }
    pub fn anim_mut(&mut self, p: Prop) -> Option<&mut Anim> {
        let l = &mut self.place;
        Some(match p {
            Prop::X => &mut l.x, Prop::Y => &mut l.y, Prop::Size => &mut l.size, Prop::W => &mut l.w, Prop::H => &mut l.h, Prop::Turn => &mut l.turn, Prop::See => &mut l.see, Prop::Left => &mut l.left, Prop::Right => &mut l.right, Prop::Top => &mut l.top, Prop::Bottom => &mut l.bottom, Prop::Round => &mut l.round, Prop::Ax => &mut l.ax, Prop::Ay => &mut l.ay,
            Prop::Speed => &mut self.speed, Prop::Gain => &mut self.tone.gain, Prop::Pan => &mut self.tone.pan,
            Prop::ShapeW => match &mut self.what { What::Shape(s) => &mut s.w, _ => return None }, Prop::ShapeH => match &mut self.what { What::Shape(s) => &mut s.h, _ => return None },
            Prop::Fx(id, n) => self.fx.iter_mut().chain(&mut self.tone.fx).find(|f| f.id == id)?.p.get_mut(n as usize)?,
            Prop::Mask(id, n) => { let m = self.masks.iter_mut().find(|m| m.id == id)?; match n { 0 => &mut m.x, 1 => &mut m.y, 2 => &mut m.w, 3 => &mut m.h, 4 => &mut m.turn, 5 => &mut m.soft, _ => &mut m.round } }
        })
    }
    pub fn props(&self) -> Vec<Prop> {
        let mut v: Vec<Prop> = if self.is_sound() { vec![] } else { Prop::PLACE.into() };
        if self.what.runs() { v.push(Prop::Speed); }
        if self.is_sound() { v.extend([Prop::Gain, Prop::Pan]); }
        if matches!(self.what, What::Shape(_)) { v.extend([Prop::ShapeW, Prop::ShapeH]); }
        for f in self.fx.iter().chain(&self.tone.fx) { for n in 0..f.p.len() { v.push(Prop::Fx(f.id, n as u8)); } }
        for m in &self.masks { for n in 0..7 { v.push(Prop::Mask(m.id, n)); } }
        v
    }
    pub fn each_anim(&mut self, mut f: impl FnMut(&mut Anim)) { for p in self.props() { if let Some(a) = self.anim_mut(p) { f(a); } } }
    /// Every time at which something has a key.
    pub fn key_times(&self) -> Vec<T> { let mut v: Vec<T> = self.props().into_iter().filter_map(|p| self.anim(p)).flat_map(|a| a.keys.iter().map(|k| k.t)).collect(); v.sort_unstable(); v.dedup(); v }
}

impl Project {
    pub fn new(name: &str, w: u32, h: u32, fps: Fps) -> Project {
        let mut p = Project { version: VERSION, name: name.into(), w, h, fps, back: [0.0; 3], media: vec![], pictures: vec![], sounds: vec![], marks: vec![], next: 1 };
        let a = p.id(); let b = p.id(); let c = p.id();
        p.pictures = vec![Arc::new(Track::new(a)), Arc::new(Track::new(b))];
        p.sounds = vec![Arc::new(Track::new(c))];
        p
    }
    pub fn id(&mut self) -> Id { self.next += 1; self.next - 1 }
    pub fn tracks(&self) -> impl Iterator<Item = &Arc<Track>> { self.pictures.iter().chain(&self.sounds) }
    pub fn clips(&self) -> impl Iterator<Item = &Arc<Clip>> { self.tracks().flat_map(|t| &t.clips) }
    pub fn clip(&self, id: Id) -> Option<&Arc<Clip>> { self.clips().find(|c| c.id == id) }
    pub fn media(&self, id: Id) -> Option<&Arc<Media>> { self.media.iter().find(|m| m.id == id) }
    pub fn track(&self, id: Id) -> Option<&Arc<Track>> { self.tracks().find(|t| t.id == id) }
    pub fn track_of(&self, clip: Id) -> Option<&Arc<Track>> { self.tracks().find(|t| t.clips.iter().any(|c| c.id == clip)) }
    pub fn end(&self) -> T { self.clips().map(|c| c.end()).max().unwrap_or(0) }
    /// Whether it can be heard or seen, with "only this one" taken into account.
    pub fn plays(&self, t: &Track) -> bool { let sound = self.sounds.iter().any(|x| x.id == t.id); t.on && (!if sound { self.sounds.iter().any(|x| x.solo) } else { self.pictures.iter().any(|x| x.solo) } || t.solo) }
    pub fn save(&self) -> String { serde_json::to_string_pretty(self).unwrap_or_default() }
    pub fn load(s: &str) -> Result<Project, String> {
        #[derive(Deserialize)] struct V { version: u32 }
        let v: V = serde_json::from_str(s).map_err(|_| "This is not an Outtake project".to_string())?;
        if v.version > VERSION { return Err("This project was made with a newer Outtake".into()); }
        let mut p: Project = serde_json::from_str(s).map_err(|e| format!("The project is damaged: {e}"))?;
        p.heal();
        Ok(p)
    }
}
impl Track { pub fn new(id: Id) -> Track { Track { id, name: String::new(), on: true, solo: false, locked: false, gain: one(), duck: 0.0, speech: false, clips: vec![] } }
    /// The clip that covers this time.
    pub fn at(&self, t: T) -> Option<usize> { let i = self.clips.partition_point(|c| c.at <= t); (i > 0 && t < self.clips[i - 1].end()).then(|| i - 1) }
    pub fn free(&self, from: T, to: T, but: &[Id]) -> bool { self.clips.iter().all(|c| c.end() <= from || c.at >= to || but.contains(&c.id)) }
}
pub const SHORTEST: T = SEC / 60;
