//! Every change that can be made on the timeline. After each of them clips on a track don't overlap, none is
//! shorter than a picture, and none reaches outside of its file.
use crate::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

impl Project {
    fn lists(&mut self) -> [&mut Vec<Arc<Track>>; 2] { [&mut self.pictures, &mut self.sounds] }
    pub fn track_mut(&mut self, id: Id) -> Option<&mut Track> { self.lists().into_iter().flatten().find(|t| t.id == id).map(Arc::make_mut) }
    pub fn clip_mut(&mut self, id: Id) -> Option<&mut Clip> {
        for t in self.lists().into_iter().flatten() { if let Some(i) = t.clips.iter().position(|c| c.id == id) { return Some(Arc::make_mut(&mut Arc::make_mut(t).clips[i])); } }
        None
    }
    /// These clips and everything tied to them.
    pub fn tied(&self, ids: &[Id]) -> Vec<Id> {
        let l: HashSet<Id> = self.clips().filter(|c| c.link != 0 && ids.contains(&c.id)).map(|c| c.link).collect();
        self.clips().filter(|c| ids.contains(&c.id) || l.contains(&c.link)).map(|c| c.id).collect()
    }
    fn locked(&self, clip: Id) -> bool { self.track_of(clip).is_some_and(|t| t.locked) }
    fn open_ones(&self, ids: &[Id]) -> Vec<Id> { ids.iter().copied().filter(|i| !self.locked(*i)).collect() }

    pub fn add_media(&mut self, mut m: Media) -> Id {
        if let Some(x) = self.media.iter().find(|x| x.path == m.path) { return x.id; }
        m.id = self.id();
        let id = m.id;
        self.media.push(Arc::new(m));
        id
    }
    pub fn media_mut(&mut self, id: Id) -> Option<&mut Media> { self.media.iter_mut().find(|m| m.id == id).map(Arc::make_mut) }
    pub fn uses(&self, media: Id) -> usize { self.clips().filter(|c| c.what.media() == Some(media)).count() }

    /// Lays a clip down where it wants to be: on that track if there is room, else on the next one that has some, else on a new one.
    pub fn lay(&mut self, c: Clip, on: Option<Id>) -> Id {
        let sound = c.is_sound();
        let list = if sound { &self.sounds } else { &self.pictures };
        let start = on.and_then(|o| list.iter().position(|t| t.id == o)).unwrap_or(0);
        let fits = |t: &Arc<Track>| !t.locked && t.free(c.at, c.end(), &[]);
        let found = (start..list.len()).find(|&i| fits(&list[i]));
        let id = match found {
            Some(i) => list[i].id,
            None => { let id = self.id(); let list = if sound { &mut self.sounds } else { &mut self.pictures }; list.push(Arc::new(Track::new(id))); id }
        };
        self.put(id, c);
        id
    }
    fn put(&mut self, track: Id, c: Clip) { if let Some(t) = self.track_mut(track) { let i = t.clips.partition_point(|x| x.at < c.at); t.clips.insert(i, Arc::new(c)); } }
    /// A new empty track; `at` counts from the bottom for pictures and from the top for sounds.
    pub fn add_track(&mut self, sound: bool, at: usize) -> Id { let id = self.id(); let l = if sound { &mut self.sounds } else { &mut self.pictures }; let at = at.min(l.len()); l.insert(at, Arc::new(Track::new(id))); id }
    pub fn remove_track(&mut self, id: Id) { self.pictures.retain(|t| t.id != id); self.sounds.retain(|t| t.id != id); self.tidy(); }
    /// Empty tracks at the outside go away by themselves.
    pub fn tidy(&mut self) {
        for (n, keep) in [(0, 2), (1, 1)] {
            while { let l = &self.lists()[n]; l.len() > keep && l.last().is_some_and(|t| t.clips.is_empty() && t.name.is_empty()) } { self.lists()[n].pop(); }
            while self.lists()[n].len() < keep { let id = self.id(); self.lists()[n].push(Arc::new(Track::new(id))); }
        }
    }

    /// Puts a file on the timeline, with each of its sounds on a track of its own.
    pub fn add_file(&mut self, media: Id, at: T, on: Option<Id>, range: Option<(T, T)>) -> Vec<Id> {
        let Some(m) = self.media(media).cloned() else { return vec![] };
        let (from, long) = match range { Some((a, b)) if !m.endless() => (a.clamp(0, m.long), (b - a).clamp(SHORTEST, (m.long - a).max(SHORTEST))), _ => (0, if m.endless() { 4 * SEC } else { m.long.max(SHORTEST) }) };
        let long = if m.endless() { long } else { let l = self.fps.time(self.fps.frame(long)); if l >= self.fps.one() { l } else { long } };
        let mut out = vec![];
        let link = if m.kind == MediaKind::Film && !m.sounds.is_empty() { self.id() } else { 0 };
        let on_sound = on.is_some_and(|o| self.sounds.iter().any(|t| t.id == o));
        if m.kind != MediaKind::Sound {
            let what = if m.endless() { What::Image { media } } else { What::Film { media } };
            let id = self.id();
            let mut c = Clip::new(id, what, at, long);
            (c.from, c.link) = (from, link);
            self.lay(c, on.filter(|_| !on_sound));
            out.push(id);
        }
        // The second sound belongs under the first, not above it.
        let mut below = on.filter(|_| on_sound);
        for v in &m.sounds {
            let id = self.id();
            let mut c = Clip::new(id, What::Sound { media, stream: v.stream }, at, long);
            (c.from, c.link, c.name) = (from, link, v.name.clone());
            let t = self.lay(c, below);
            below = Some(t);
            out.push(id);
        }
        out
    }

    pub fn take(&mut self, ids: &[Id]) -> Vec<(Id, Clip)> {
        let mut out = vec![];
        for t in self.lists().into_iter().flatten() {
            if !t.clips.iter().any(|c| ids.contains(&c.id)) { continue; }
            let t = Arc::make_mut(t);
            let id = t.id;
            t.clips.retain(|c| if ids.contains(&c.id) { out.push((id, (**c).clone())); false } else { true });
        }
        out
    }
    /// Takes clips away. With `close`, what comes later moves up, on all tracks alike, so nothing gets out of step.
    pub fn remove(&mut self, ids: &[Id], close: bool) {
        let gone = self.take(&self.open_ones(ids));
        if close { let r = joined(gone.iter().map(|(_, c)| (c.at, c.end())).collect()); for (a, b) in r.into_iter().rev() { self.close(a, b); } }
        self.tidy();
        self.check_cuts();
    }
    /// Moves everything after `b` to the left by up to `b - a`, as far as every track allows. Says by how much.
    pub fn close(&mut self, a: T, b: T) -> T {
        let mut by = b - a;
        for t in self.tracks().filter(|t| !t.locked) {
            if let Some(i) = t.clips.iter().position(|c| c.at >= b) { by = by.min(t.clips[i].at - if i > 0 { t.clips[i - 1].end() } else { 0 }); }
        }
        // All or nothing: half a gap closed would only be confusing.
        if by < b - a { return 0; }
        self.shift(b, -by);
        by
    }
    fn shift(&mut self, from: T, by: T) {
        for t in self.lists().into_iter().flatten() { if !t.locked && t.clips.iter().any(|c| c.at >= from) { for c in &mut Arc::make_mut(t).clips { if c.at >= from { Arc::make_mut(c).at += by; } } } }
        for m in &mut self.marks { if m.t >= from { m.t = (m.t + by).max(0); } }
    }
    /// Makes room at a time: what comes later moves right. What lies across is cut on the tracks that need the room, and with it what is linked. Music and titles elsewhere stay whole.
    pub fn open(&mut self, at: T, long: T, on: &[Id]) {
        let ids: Vec<Id> = self.tracks().filter(|t| !t.locked).flat_map(|t| t.clips.iter().filter(|c| c.at < at && c.end() > at && (c.link != 0 || on.contains(&t.id)))).map(|c| c.id).collect();
        self.split(&ids, at);
        self.shift(at, long);
    }
    /// Cuts this stretch out of all tracks and closes the gap.
    pub fn cut_out(&mut self, a: T, b: T) {
        if b <= a { return; }
        for t in [a, b] { let ids: Vec<Id> = self.clips().filter(|c| c.at < t && c.end() > t).map(|c| c.id).collect(); let ids = self.open_ones(&ids); self.split(&ids, t); }
        let ids: Vec<Id> = self.clips().filter(|c| c.at >= a && c.end() <= b).map(|c| c.id).collect();
        let ids = self.open_ones(&ids);
        self.take(&ids);
        self.close(a, b);
        self.tidy();
        self.check_cuts();
    }

    /// Cuts clips in two. Gives the right halves.
    pub fn split(&mut self, ids: &[Id], t: T) -> Vec<Id> {
        let mut links: HashMap<Id, Id> = HashMap::new();
        let mut out = vec![];
        for id in ids {
            let Some(c) = self.clip(*id).cloned() else { continue };
            if t - c.at < SHORTEST || c.end() - t < SHORTEST || self.locked(*id) { continue; }
            let track = self.track_of(*id).unwrap().id;
            let new = self.id();
            let link = if c.link == 0 { 0 } else { *links.entry(c.link).or_insert_with(|| { self.next += 1; self.next - 1 }) };
            let (l, mut r) = c.halves(t - c.at);
            (r.id, r.link) = (new, link);
            for f in r.fx.iter_mut().chain(&mut r.tone.fx) { f.id = self.next; self.next += 1; }
            for m in &mut r.masks { m.id = self.next; self.next += 1; }
            *self.clip_mut(*id).unwrap() = l;
            self.put(track, r);
            out.push(new);
        }
        self.check_cuts();
        out
    }

    /// Moves clips by a time and a number of tracks, for pictures (up is positive) and for sounds (down is). Where there is no room they go to the next free track.
    pub fn shove(&mut self, ids: &[Id], by: T, tracks: [i32; 2], insert: bool) {
        let ids = self.open_ones(ids);
        let first = self.clips().filter(|c| ids.contains(&c.id)).map(|c| c.at).min().unwrap_or(0);
        let by = by.max(-first);
        if ids.is_empty() || by == 0 && tracks == [0, 0] { return; }
        let mut gone = self.take(&ids);
        gone.sort_by_key(|(_, c)| c.at);
        if insert {
            let r = joined(gone.iter().map(|(_, c)| (c.at, c.end())).collect());
            let (a, b) = (first + by, first + by + r.last().map_or(0, |x| x.1) - r[0].0);
            let was = r[0];
            // First the hole it leaves closes, then a new one opens.
            let shut = if r.len() == 1 { self.close(was.0, was.1) } else { 0 };
            let a2 = if a > was.0 { a - shut.min(a - was.0) } else { a };
            let on: Vec<Id> = gone.iter().filter_map(|(t, c)| { let s = c.is_sound(); let l = if s { &self.sounds } else { &self.pictures }; let i = l.iter().position(|x| x.id == *t)? as i32 + tracks[s as usize]; l.get(i.max(0) as usize).map(|t| t.id) }).collect();
            self.open(a2, b - a, &on);
            for (_, c) in &mut gone { c.at += a2 - first; }
        } else { for (_, c) in &mut gone { c.at += by; } }
        // The one that is pulled lays down first, so that it gets the track under the pointer.
        for (t, c) in gone {
            let sound = c.is_sound();
            let list = if sound { &self.sounds } else { &self.pictures };
            let i = list.iter().position(|x| x.id == t).unwrap_or(0) as i32 + tracks[sound as usize];
            // Pulled out past the last one: a new track.
            while i >= if sound { self.sounds.len() } else { self.pictures.len() } as i32 && i < 64 { self.add_track(sound, usize::MAX); }
            let list = if sound { &self.sounds } else { &self.pictures };
            let on = list[i.clamp(0, list.len() as i32 - 1) as usize].id;
            self.lay(c, Some(on));
        }
        self.tidy();
        self.check_cuts();
    }

    /// How far an edge could go: the file, the neighbours, the shortest length.
    pub fn reach(&self, id: Id, left: bool, close: bool) -> (T, T) {
        let Some(c) = self.clip(id) else { return (0, 0) };
        let t = self.track_of(id).unwrap();
        let i = t.clips.iter().position(|x| x.id == id).unwrap();
        // What is left of the file on that side, in time on the timeline.
        let spare = if !c.what.runs() { T::MAX / 4 } else {
            let m = c.what.media().and_then(|m| self.media(m)).map_or(0, |m| m.long);
            let (a, b) = (c.from, (m - c.from - c.span()).max(0));
            let file = if left != c.back { a } else { b };
            let v = c.speed.at(if left { 0 } else { c.long }) as f64;
            if v <= 1e-3 { T::MAX / 4 } else { (file as f64 / v).floor() as T }
        };
        if left { let wall = if close { T::MIN / 4 } else { i.checked_sub(1).map_or(0, |i| t.clips[i].end()) }; ((c.at - spare).max(wall), c.end() - SHORTEST) }
        else { let wall = if close { T::MAX / 4 } else { t.clips.get(i + 1).map_or(T::MAX / 4, |n| n.at) }; (c.at + SHORTEST, (c.end().saturating_add(spare)).min(wall)) }
    }
    /// Pulls the left or right edge of clips to a time. All of them move by the same amount, as far as each can.
    /// With `close`, everything later follows.
    pub fn trim(&mut self, ids: &[Id], left: bool, by: T, close: bool) -> T {
        let ids = self.open_ones(ids);
        let mut by = by;
        for id in &ids { let Some(c) = self.clip(*id) else { continue }; let e = if left { c.at } else { c.end() }; let (a, b) = self.reach(*id, left, close); by = by.clamp((a - e).min(0), (b - e).max(0)); }
        if by == 0 { return 0; }
        let edge = ids.iter().filter_map(|i| self.clip(*i)).map(|c| c.end()).min().unwrap_or(0);
        if close && by != 0 {
            // Room is made before it is needed, and closed after.
            let grow = if left { -by } else { by };
            if grow > 0 { self.shift(edge, grow); }
            for id in &ids { if let Some(c) = self.clip_mut(*id) { if left { c.trim_left(by); c.at -= by; } else { c.trim_right(by); } } }
            if grow < 0 { let to = self.close(edge + grow, edge); if to < -grow { /* Something on another track is in the way: the gap stays. */ } }
        } else { for id in &ids { if let Some(c) = self.clip_mut(*id) { if left { c.trim_left(by) } else { c.trim_right(by) } } } }
        self.check_cuts();
        by
    }
    /// Moves the border between two clips that touch.
    pub fn roll(&mut self, a: Id, b: Id, by: T) -> T {
        let (Some(x), Some(y)) = (self.clip(a), self.clip(b)) else { return 0 };
        let e = x.end();
        if e != y.at { return 0; }
        let (l1, h1) = self.reach(a, false, true);
        let (l2, h2) = self.reach(b, true, true);
        let by = by.clamp(l1.max(l2) - e, h1.min(h2) - e);
        if let Some(c) = self.clip_mut(a) { c.trim_right(by); }
        if let Some(c) = self.clip_mut(b) { c.trim_left(by); }
        self.check_cuts();
        by
    }
    /// Shows another part of the file in the same place.
    pub fn slip(&mut self, ids: &[Id], by: T) -> T {
        let mut by = by;
        for id in ids { let Some(c) = self.clip(*id) else { continue }; if !c.what.runs() { continue; } let m = c.what.media().and_then(|m| self.media(m)).map_or(0, |m| m.long); by = by.clamp(-c.from, (m - c.span() - c.from).max(0)); }
        for id in ids { if let Some(c) = self.clip_mut(*id) && c.what.runs() { c.from += by; } }
        by
    }
    /// The same part of the file, faster or slower. Later clips make room when it gets longer.
    pub fn pace(&mut self, ids: &[Id], rate: f32) {
        let rate = rate.clamp(0.05, 100.0);
        let ids = self.open_ones(ids);
        let mut grow: T = 0;
        let mut edge = T::MAX;
        let mut new = vec![];
        for id in &ids {
            let Some(c) = self.clip(*id) else { continue };
            if !c.what.runs() { continue; }
            // Never so fast that less than a picture is left.
            let rate = rate.min(c.span() as f32 / SHORTEST as f32);
            let long = ((c.span() as f64 / rate as f64).floor() as T).max(SHORTEST);
            new.push((*id, long, c.long as f64, rate));
            let t = self.track_of(*id).unwrap();
            let next = t.clips.iter().find(|x| x.at >= c.end()).map_or(T::MAX / 4, |n| n.at);
            if c.at + long > next { grow = grow.max(c.at + long - next); edge = edge.min(c.end()); }
        }
        if grow > 0 { self.shift(edge, grow); }
        for (id, long, was, rate) in new { if let Some(c) = self.clip_mut(id) { c.speed = Anim::new(rate); c.long = long; let k = long as f64 / was; for p in c.props() { if p != Prop::Speed && let Some(a) = c.anim_mut(p) { a.stretch(k); } } } }
        self.check_cuts();
    }
    /// Changes the pace inside of a clip and keeps its length on the timeline, if the file is long enough for it.
    pub fn fit_speed(&mut self, id: Id) {
        let Some(c) = self.clip(id) else { return };
        let Some(m) = c.what.media().and_then(|m| self.media(m)) else { return };
        let room = m.long - c.from;
        if c.span() <= room { return; }
        let (mut lo, mut hi) = (SHORTEST, c.long);
        while hi - lo > 1 { let k = (lo + hi) / 2; if c.speed.sum(k) as T <= room { lo = k } else { hi = k } }
        if let Some(c) = self.clip_mut(id) { c.long = lo.max(SHORTEST); }
        self.check_cuts();
    }

    /// Lays copies down at a time, in the same arrangement.
    pub fn paste(&mut self, clips: &[(Id, Clip)], at: T) -> Vec<Id> {
        let first = clips.iter().map(|c| c.1.at).min().unwrap_or(0);
        let mut links = HashMap::new();
        let mut out = vec![];
        for (track, c) in clips {
            if c.what.media().is_some_and(|m| self.media(m).is_none()) { continue; }
            let mut c = c.clone();
            c.at = c.at - first + at;
            c.id = self.id();
            if c.link != 0 { c.link = *links.entry(c.link).or_insert_with(|| { self.next += 1; self.next - 1 }); }
            for f in c.fx.iter_mut().chain(&mut c.tone.fx) { f.id = self.next; self.next += 1; }
            for m in &mut c.masks { m.id = self.next; self.next += 1; }
            out.push(c.id);
            self.lay(c, Some(*track));
        }
        self.check_cuts();
        out
    }
    /// The clip that ends right where this one begins.
    pub fn before(&self, id: Id) -> Option<&Arc<Clip>> { let t = self.track_of(id)?; let i = t.clips.iter().position(|c| c.id == id)?; let p = t.clips.get(i.checked_sub(1)?)?; (p.end() == t.clips[i].at).then_some(p) }
    /// How long a transition into this clip can be: no longer than the shorter of the two.
    pub fn cut_room(&self, id: Id) -> T { match (self.before(id), self.clip(id)) { (Some(a), Some(b)) => a.long.min(b.long), _ => 0 } }
    /// A transition needs two clips that touch.
    fn check_cuts(&mut self) {
        let bad: Vec<(Id, T)> = self.clips().filter(|c| c.cut.is_some()).map(|c| (c.id, self.cut_room(c.id))).filter(|(id, r)| self.clip(*id).unwrap().cut.as_ref().unwrap().long > *r).collect();
        for (id, r) in bad { if let Some(c) = self.clip_mut(id) { if r < SHORTEST * 2 { c.cut = None } else if let Some(x) = &mut c.cut { x.long = r } } }
    }
    /// Puts right whatever a file from elsewhere may have wrong.
    pub fn heal(&mut self) {
        let most = self.tracks().map(|t| t.id).chain(self.clips().flat_map(|c| [c.id, c.link].into_iter().chain(c.fx.iter().chain(&c.tone.fx).map(|f| f.id)).chain(c.masks.iter().map(|m| m.id)))).chain(self.media.iter().map(|m| m.id)).max().unwrap_or(0);
        self.next = self.next.max(most + 1);
        (self.w, self.h) = (self.w.clamp(16, 8192) & !1, self.h.clamp(16, 8192) & !1);
        if self.fps.n <= 0 || self.fps.d <= 0 || self.fps.f() > 240.0 { self.fps = Fps::new(60); }
        for sound in [false, true] {
            let n = if sound { self.sounds.len() } else { self.pictures.len() };
            let mut homeless = vec![];
            for i in 0..n {
                let list = if sound { &mut self.sounds } else { &mut self.pictures };
                let t = &list[i];
                let ok = t.clips.windows(2).all(|w| w[0].end() <= w[1].at) && t.clips.iter().all(|c| c.long >= SHORTEST && c.at >= 0 && c.is_sound() == sound);
                if ok { continue; }
                let t = Arc::make_mut(&mut list[i]);
                let id = t.id;
                let mut old = std::mem::take(&mut t.clips);
                old.sort_by_key(|c| c.at);
                for c in old {
                    let mut c = (*c).clone();
                    c.long = c.long.max(SHORTEST);
                    c.at = c.at.max(0);
                    if c.is_sound() != sound || t.clips.last().is_some_and(|l| l.end() > c.at) { homeless.push((id, c)); } else { t.clips.push(Arc::new(c)); }
                }
            }
            for (t, c) in homeless { self.lay(c, Some(t)); }
        }
        // An effect that got a new control since then.
        let ids: Vec<Id> = self.clips().filter(|c| c.fx.iter().chain(&c.tone.fx).any(|f| fx::effect(&f.kind).or(fx::sound_effect(&f.kind)).is_some_and(|d| d.params.len() > f.p.len()))).map(|c| c.id).collect();
        for id in ids { if let Some(c) = self.clip_mut(id) { for f in c.fx.iter_mut().chain(&mut c.tone.fx) { if let Some(d) = fx::effect(&f.kind).or(fx::sound_effect(&f.kind)) { for p in d.params.iter().skip(f.p.len()) { f.p.push(p.def.into()); } } } } }
        self.tidy();
        self.check_cuts();
    }
}

impl Clip {
    /// Both halves; the caller gives the right one its own number.
    pub fn halves(&self, t: T) -> (Clip, Clip) {
        let (mut l, mut r) = (self.clone(), self.clone());
        l.long = t;
        (r.at, r.long) = (self.at + t, self.long - t);
        for p in self.props() { if let (Some(a), Some(x), Some(y)) = (self.anim(p), l.anim_mut(p), r.anim_mut(p)) && a.moves() { (*x, *y) = a.split(t); } }
        let used = self.speed.sum(t).round() as T;
        if self.what.runs() { if self.back { l.from = self.from + self.span() - used; } else { r.from = self.from + used; } }
        l.leave = None; l.tone.fall = 0;
        r.enter = None; r.tone.rise = 0; r.cut = None;
        l.split_words(&mut r, t);
        (l, r)
    }
    fn split_words(&mut self, r: &mut Clip, t: T) {
        let (What::Text(a), What::Text(b)) = (&mut self.what, &mut r.what) else { return };
        if a.words.is_empty() { return; }
        let (a, b) = (Arc::make_mut(a), Arc::make_mut(b));
        a.words.retain(|w| w.from < t);
        b.words.retain(|w| w.from >= t);
        for w in &mut b.words { w.from -= t; w.to -= t; }
        let s = |w: &[Word]| w.iter().map(|w| w.s.as_str()).collect::<Vec<_>>().join(" ");
        a.s = s(&a.words);
        b.s = s(&b.words);
    }
    /// The left edge moves by so much; everything inside stays at its time.
    pub fn trim_left(&mut self, by: T) {
        let used = if by >= 0 { self.speed.sum(by) } else { by as f64 * self.speed.at(0) as f64 }.round() as T;
        if self.what.runs() && !self.back { self.from = (self.from + used).max(0); }
        for p in self.props() { if let Some(a) = self.anim_mut(p) && a.moves() { if by > 0 { a.cut(by); } a.shift(-by); if by > 0 { let v = a.at(0); a.keys.retain(|k| k.t >= 0); if a.keys.is_empty() { a.v = v; } } } }
        if let What::Text(t) = &mut self.what && !t.words.is_empty() { let t = Arc::make_mut(t); for w in &mut t.words { w.from -= by; w.to -= by; } }
        self.at += by;
        self.long -= by;
    }
    pub fn trim_right(&mut self, by: T) {
        if self.what.runs() && self.back { let was = self.span(); self.long += by; self.from = (self.from + was - self.span()).max(0); } else { self.long += by; }
    }
}
/// Overlapping stretches become one.
pub fn joined(mut v: Vec<(T, T)>) -> Vec<(T, T)> {
    v.sort_unstable();
    let mut o: Vec<(T, T)> = vec![];
    for (a, b) in v { match o.last_mut() { Some(l) if a <= l.1 => l.1 = l.1.max(b), _ => o.push((a, b)) } }
    o
}
