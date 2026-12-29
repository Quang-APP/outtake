use outtake_core::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

const LIMIT: T = 24 * 60 * 60 * SEC;
pub fn time(s: f64) -> Result<T, String> {
    if s.is_finite() && (0.0..=secs(LIMIT)).contains(&s) {
        Ok(from_secs(s))
    } else {
        Err("Time must be 0..86400 seconds".into())
    }
}
fn delta(s: f64) -> Result<T, String> {
    if s.is_finite() && s.abs() <= secs(LIMIT) {
        Ok(from_secs(s))
    } else {
        Err("Invalid time delta".into())
    }
}
fn span(s: f64) -> Result<T, String> {
    let t = time(s)?;
    if t < SHORTEST {
        Err("Clip must be at least 1/60 second".into())
    } else {
        Ok(t)
    }
}
fn interval(a: f64, b: f64) -> Result<(T, T), String> {
    let (a, b) = (time(a)?, time(b)?);
    if b - a < SHORTEST {
        Err("Range must have positive length (at least 1/60 second)".into())
    } else {
        Ok((a, b))
    }
}
fn rate(f: Fps) -> bool {
    f.n > 0 && f.d > 0 && (1.0..=240.0).contains(&f.f())
}
fn size(w: u32, h: u32) -> bool {
    (16..=8192).contains(&w) && (16..=8192).contains(&h) && w % 2 == 0 && h % 2 == 0
}
fn number(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && v >= lo && v <= hi
}
fn anim(a: &Anim, lo: f32, hi: f32) -> bool {
    number(a.v, lo, hi)
        && a.keys.len() <= 4096
        && a.keys
            .iter()
            .all(|k| k.t.abs_diff(0) <= LIMIT as u64 && number(k.v, lo, hi))
        && a.keys.windows(2).all(|w| w[0].t < w[1].t)
}
fn rgba(c: &[f32]) -> bool {
    c.iter().all(|v| number(*v, 0., 1.))
}
fn id_check(ids: &mut HashSet<Id>, id: Id) -> Result<(), String> {
    if id == 0 || id > 1_000_000_000_000 || !ids.insert(id) {
        Err(format!("Invalid or duplicated object ID {id}"))
    } else {
        Ok(())
    }
}
pub fn validate(p: &Project) -> Result<(), String> {
    if p.version != VERSION || !size(p.w, p.h) || !rate(p.fps) || !rgba(&p.back) {
        return Err("Invalid native project version, canvas, background, or frame rate".into());
    }
    if p.pictures.is_empty()
        || p.sounds.is_empty()
        || p.pictures.len() > 128
        || p.sounds.len() > 128
        || p.media.len() > 10000
        || p.marks.len() > 10000
        || p.clips().count() > 50000
    {
        return Err("Project exceeds supported limits, or has no tracks".into());
    }
    if p.name.len() > 4096 || p.next == 0 || p.next > 1_000_000_000_000 {
        return Err("Invalid project name or ID counter".into());
    }
    let mut ids = HashSet::new();
    let mut links = HashSet::new();
    let media = p.media.iter().map(|m| (m.id, m)).collect::<HashMap<_, _>>();
    for m in &p.media {
        id_check(&mut ids, m.id)?;
        if m.path.is_empty()
            || m.path.len() > 32768
            || m.long < 0
            || m.long > LIMIT
            || m.w > 32768
            || m.h > 32768
            || m.sounds.len() > 128
            || m.fps.is_some_and(|f| !rate(f))
        {
            return Err(format!("Invalid media {}", m.id));
        }
    }
    for (sound, tracks) in [(false, &p.pictures), (true, &p.sounds)] {
        for t in tracks {
            id_check(&mut ids, t.id)?;
            if t.name.len() > 4096 || !anim(&t.gain, 0., 16.) || !number(t.duck, 0., 1.) {
                return Err(format!("Invalid track controls {}", t.id));
            }
            let mut end = 0;
            let mut prev_long = 0;
            for c in &t.clips {
                id_check(&mut ids, c.id)?;
                if c.link != 0 {
                    links.insert(c.link);
                }
                if c.at < end
                    || c.at > LIMIT
                    || c.long < SHORTEST
                    || c.long > LIMIT
                    || c.at.checked_add(c.long).is_none_or(|e| e > LIMIT)
                    || c.from < 0
                    || c.from > LIMIT
                    || c.is_sound() != sound
                {
                    return Err(format!(
                        "Invalid timing, overlap or track kind for clip {}",
                        c.id
                    ));
                }
                let cut_room = if end == c.at {
                    prev_long.min(c.long)
                } else {
                    0
                };
                end = c.end();
                prev_long = c.long;
                if c.name.len() > 4096
                    || !number(c.smear, 0., 10.)
                    || c.tone.rise < 0
                    || c.tone.fall < 0
                    || c.tone.rise > LIMIT
                    || c.tone.fall > LIMIT
                {
                    return Err(format!("Invalid controls for clip {}", c.id));
                }
                if let Some(mid) = c.what.media() {
                    let m = media
                        .get(&mid)
                        .ok_or_else(|| format!("Missing media {mid} for clip {}", c.id))?;
                    let good = match c.what {
                        What::Film { .. } => m.kind == MediaKind::Film,
                        What::Sound { stream, .. } => m.sounds.iter().any(|s| s.stream == stream),
                        What::Image { .. } => m.endless(),
                        What::Keys { .. } => m.take.is_some(),
                        _ => true,
                    };
                    if !good {
                        return Err(format!("Media kind or stream mismatch for clip {}", c.id));
                    }
                    if c.what.runs()
                        && (!anim(&c.speed, 0., 100.)
                            || c.from.saturating_add(c.span()) > m.long.saturating_add(p.fps.one()))
                    {
                        return Err(format!(
                            "Clip {} exceeds source media duration or has invalid speed",
                            c.id
                        ));
                    }
                }
                for prop in c.props() {
                    let a = c.anim(prop).ok_or("Missing animation")?;
                    let (lo, hi) = match prop {
                        Prop::See
                        | Prop::Left
                        | Prop::Right
                        | Prop::Top
                        | Prop::Bottom
                        | Prop::Round => (0., 1.),
                        Prop::Speed => (0., 100.),
                        Prop::Turn => (-36000., 36000.),
                        Prop::Pan => (-1., 1.),
                        Prop::Gain => (-120., 60.),
                        Prop::Size | Prop::ShapeW | Prop::ShapeH => (0., 100.),
                        _ => (-10000., 10000.),
                    };
                    if !anim(a, lo, hi) {
                        return Err(format!("Invalid animation {:?} on clip {}", prop, c.id));
                    }
                }
                if c.fx.len() + c.tone.fx.len() > 128 || c.masks.len() > 64 {
                    return Err(format!("Too many effects/masks on clip {}", c.id));
                }
                for (audio, fx) in [(false, &c.fx), (true, &c.tone.fx)] {
                    for f in fx {
                        id_check(&mut ids, f.id)?;
                        if !audio && f.kind == "shader" {
                            if f.p.len() != 4 || f.text.len() > 65536 {
                                return Err("Invalid custom shader".into());
                            }
                            continue;
                        }
                        let def = if audio {
                            outtake_core::fx::sound_effect(&f.kind)
                        } else {
                            outtake_core::fx::effect(&f.kind)
                        }
                        .ok_or_else(|| format!("Unknown effect: {}", f.kind))?;
                        if def.params.len() != f.p.len() {
                            return Err(format!("Wrong parameter count for effect {}", f.kind));
                        }
                        for (a, d) in f.p.iter().zip(def.params) {
                            if !anim(a, d.min, d.max) {
                                return Err(format!(
                                    "Effect {} parameter {} outside {}..{}",
                                    f.kind, d.name, d.min, d.max
                                ));
                            }
                        }
                    }
                }
                for m in &c.masks {
                    id_check(&mut ids, m.id)?;
                    if m.points.len() > 4096
                        || m.points.iter().flatten().any(|v| !number(*v, -100., 100.))
                    {
                        return Err("Invalid mask points".into());
                    }
                }
                if let Some(cut) = &c.cut {
                    let d = fx::transition(&cut.kind).ok_or("Unknown transition")?;
                    if cut.long < SHORTEST
                        || cut.long > cut_room
                        || cut.p.len() != d.params.len()
                        || cut
                            .p
                            .iter()
                            .zip(d.params)
                            .any(|(v, p)| !number(*v, p.min, p.max))
                    {
                        return Err(format!("Invalid transition on clip {}", c.id));
                    }
                }
                for m in [c.enter, c.leave].into_iter().flatten() {
                    if m.1 < 0 || m.1 > LIMIT {
                        return Err("Invalid entrance/exit duration".into());
                    }
                }
                match &c.what {
                    What::Text(t) => {
                        if t.s.len() > 65536
                            || t.font.len() > 256
                            || !number(t.size, 0.001, 10.)
                            || !rgba(&t.color)
                            || t.color2.as_ref().is_some_and(|v| !rgba(v))
                            || !rgba(&t.edge_color)
                            || !rgba(&t.shadow_color)
                            || !rgba(&t.spoken_color)
                            || t.words.len() > 10000
                            || t.words.iter().any(|w| {
                                w.from.abs_diff(0) > LIMIT as u64
                                    || w.to.abs_diff(0) > LIMIT as u64
                                    || w.to < w.from
                            })
                            || t.alive > 4
                        {
                            return Err("Invalid text/caption controls".into());
                        }
                    }
                    What::Shape(s) => {
                        if !rgba(&s.fill)
                            || !rgba(&s.edge_color)
                            || s.fill2.as_ref().is_some_and(|v| !rgba(v))
                            || !number(s.edge, 0., 10.)
                            || !number(s.round, 0., 1.)
                        {
                            return Err("Invalid shape controls".into());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for l in links {
        if l >= p.next || ids.contains(&l) {
            return Err(format!("Invalid link ID {l}"));
        }
    }
    if ids.into_iter().max().unwrap_or(0) >= p.next {
        return Err("Project ID counter precedes existing objects".into());
    }
    if p.marks
        .iter()
        .any(|m| m.t < 0 || m.t > LIMIT || m.name.len() > 4096)
    {
        return Err("Invalid timeline marker".into());
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    ProjectSettings {
        name: Option<String>,
        width: Option<u32>,
        height: Option<u32>,
        fps: Option<Fps>,
        background: Option<[f32; 3]>,
    },
    AddTrack {
        sound: bool,
        index: Option<usize>,
        name: Option<String>,
    },
    SetTrack {
        id: Id,
        name: Option<String>,
        on: Option<bool>,
        solo: Option<bool>,
        locked: Option<bool>,
        gain: Option<Anim>,
        duck: Option<f32>,
        speech: Option<bool>,
    },
    MoveTrack {
        id: Id,
        index: usize,
    },
    RemoveTrack {
        id: Id,
        #[serde(default)]
        allow_nonempty: bool,
    },
    PlaceMedia {
        media_id: Id,
        at: f64,
        track_id: Option<Id>,
        source_start: Option<f64>,
        source_end: Option<f64>,
    },
    RemoveMedia {
        media_id: Id,
    },
    AddText {
        at: f64,
        duration: f64,
        track_id: Option<Id>,
        text: String,
        font: Option<String>,
        size: Option<f32>,
        color: Option<[f32; 4]>,
        x: Option<f32>,
        y: Option<f32>,
    },
    AddShape {
        at: f64,
        duration: f64,
        track_id: Option<Id>,
        figure: Figure,
        fill: Option<[f32; 4]>,
        width: Option<f32>,
        height: Option<f32>,
        x: Option<f32>,
        y: Option<f32>,
    },
    AddAdjustment {
        at: f64,
        duration: f64,
        track_id: Option<Id>,
    },
    AddKeys {
        at: f64,
        duration: f64,
        track_id: Option<Id>,
        media_id: Id,
        style: Option<u8>,
    },
    SetClip {
        id: Id,
        name: Option<String>,
        color: Option<u8>,
        on: Option<bool>,
        source_start: Option<f64>,
        reverse: Option<bool>,
        preserve_pitch: Option<bool>,
        blend: Option<Blend>,
        smear: Option<f32>,
        hard: Option<bool>,
        text: Option<Text>,
        shape: Option<Shape>,
        fade_in: Option<f64>,
        fade_out: Option<f64>,
        enter: Option<(moves::Move, T)>,
        leave: Option<(moves::Move, T)>,
        #[serde(default)]
        clear_enter: bool,
        #[serde(default)]
        clear_leave: bool,
    },
    SetAnimation {
        id: Id,
        property: String,
        animation: Anim,
        effect_id: Option<Id>,
        mask_id: Option<Id>,
        parameter: Option<u8>,
    },
    AddEffect {
        id: Id,
        kind: String,
        #[serde(default)]
        audio: bool,
        parameters: Option<Vec<Anim>>,
        text: Option<String>,
    },
    SetEffect {
        id: Id,
        effect_id: Id,
        on: Option<bool>,
        parameters: Option<Vec<Anim>>,
        text: Option<String>,
    },
    RemoveEffect {
        id: Id,
        effect_id: Id,
    },
    MoveEffect {
        id: Id,
        effect_id: Id,
        index: usize,
    },
    AddMask {
        id: Id,
        kind: MaskKind,
        x: Option<Anim>,
        y: Option<Anim>,
        width: Option<Anim>,
        height: Option<Anim>,
        turn: Option<Anim>,
        soft: Option<Anim>,
        round: Option<Anim>,
        invert: Option<bool>,
        points: Option<Vec<[f32; 2]>>,
        rides: Option<bool>,
    },
    RemoveMask {
        id: Id,
        mask_id: Id,
    },
    SetMask {
        id: Id,
        mask_id: Id,
        invert: Option<bool>,
        points: Option<Vec<[f32; 2]>>,
        rides: Option<bool>,
    },
    SetTransition {
        id: Id,
        kind: Option<String>,
        duration: Option<f64>,
        parameters: Option<Vec<f32>>,
    },
    Link {
        ids: Vec<Id>,
        #[serde(default)]
        unlink: bool,
    },
    Split {
        ids: Vec<Id>,
        at: f64,
        #[serde(default = "yes")]
        linked: bool,
    },
    Move {
        ids: Vec<Id>,
        delta: f64,
        #[serde(default)]
        track_offset: [i32; 2],
        #[serde(default)]
        insert: bool,
        #[serde(default = "yes")]
        linked: bool,
    },
    Trim {
        ids: Vec<Id>,
        left: bool,
        delta: f64,
        #[serde(default)]
        ripple: bool,
        #[serde(default = "yes")]
        linked: bool,
    },
    Roll {
        left_id: Id,
        right_id: Id,
        delta: f64,
    },
    Slip {
        ids: Vec<Id>,
        delta: f64,
        #[serde(default = "yes")]
        linked: bool,
    },
    Pace {
        ids: Vec<Id>,
        rate: f32,
        #[serde(default = "yes")]
        linked: bool,
    },
    Duplicate {
        ids: Vec<Id>,
        at: f64,
        #[serde(default = "yes")]
        linked: bool,
    },
    RemoveClips {
        ids: Vec<Id>,
        #[serde(default)]
        ripple: bool,
        #[serde(default = "yes")]
        linked: bool,
    },
    CutRange {
        start: f64,
        end: f64,
    },
    OpenGap {
        at: f64,
        duration: f64,
        track_ids: Vec<Id>,
    },
    CloseGap {
        start: f64,
        end: f64,
    },
    AddMarker {
        at: f64,
        name: String,
        color: Option<u8>,
    },
    RemoveMarker {
        index: usize,
    },
}
fn yes() -> bool {
    true
}
fn track(p: &Project, id: Option<Id>, sound: bool) -> Result<Option<Id>, String> {
    if let Some(id) = id {
        let t = p.track(id).ok_or("Unknown track ID")?;
        if t.locked || p.sounds.iter().any(|t| t.id == id) != sound {
            return Err("Track is locked or has the wrong type".into());
        }
    }
    Ok(id)
}
fn selected(p: &Project, ids: &[Id], linked: bool) -> Result<Vec<Id>, String> {
    if ids.is_empty() || ids.len() > 10000 {
        return Err("Provide 1..10000 clip IDs".into());
    }
    if ids.iter().any(|id| p.clip(*id).is_none()) {
        return Err("Unknown clip ID".into());
    }
    let ids = if linked {
        p.tied(ids)
    } else {
        let mut v = ids.to_vec();
        v.sort_unstable();
        v.dedup();
        v
    };
    if ids
        .iter()
        .any(|id| p.track_of(*id).is_some_and(|t| t.locked))
    {
        return Err("An affected clip is on a locked track".into());
    }
    Ok(ids)
}
fn clip(p: &mut Project, id: Id) -> Result<&mut Clip, String> {
    selected(p, &[id], false)?;
    p.clip_mut(id).ok_or("Unknown clip".into())
}
fn add(
    p: &mut Project,
    what: What,
    at: f64,
    duration: f64,
    on: Option<Id>,
    pos: (Option<f32>, Option<f32>),
) -> Result<Value, String> {
    let on = track(p, on, false)?;
    let id = p.id();
    let mut c = Clip::new(id, what, time(at)?, span(duration)?);
    if let Some(x) = pos.0 {
        c.place.x = x.into();
    }
    if let Some(y) = pos.1 {
        c.place.y = y.into();
    }
    let t = p.lay(c, on);
    Ok(json!({"clip_id":id,"track_id":t}))
}
fn prop(
    name: &str,
    effect: Option<Id>,
    mask: Option<Id>,
    parameter: Option<u8>,
) -> Result<Prop, String> {
    Ok(match name {
        "x" => Prop::X,
        "y" => Prop::Y,
        "size" => Prop::Size,
        "w" => Prop::W,
        "h" => Prop::H,
        "turn" => Prop::Turn,
        "opacity" => Prop::See,
        "left" => Prop::Left,
        "right" => Prop::Right,
        "top" => Prop::Top,
        "bottom" => Prop::Bottom,
        "round" => Prop::Round,
        "ax" => Prop::Ax,
        "ay" => Prop::Ay,
        "speed" => Prop::Speed,
        "gain" => Prop::Gain,
        "pan" => Prop::Pan,
        "shape_width" => Prop::ShapeW,
        "shape_height" => Prop::ShapeH,
        "effect" => Prop::Fx(
            effect.ok_or("effect_id required")?,
            parameter.ok_or("parameter required")?,
        ),
        "mask" => {
            let i = parameter.ok_or("parameter required")?;
            if i > 6 {
                return Err("Mask parameter 0..6".into());
            }
            Prop::Mask(mask.ok_or("mask_id required")?, i)
        }
        _ => return Err("Unknown animation property".into()),
    })
}
pub fn apply(p: &mut Project, e: Edit) -> Result<Value, String> {
    use Edit::*;
    let mut r = json!({});
    match e {
        ProjectSettings {
            name,
            width,
            height,
            fps,
            background,
        } => {
            if let Some(v) = name {
                p.name = v;
            }
            if let Some(v) = width {
                p.w = v;
            }
            if let Some(v) = height {
                p.h = v;
            }
            if let Some(v) = fps {
                p.fps = v;
            }
            if let Some(v) = background {
                p.back = v;
            }
        }
        AddTrack { sound, index, name } => {
            let id = p.add_track(sound, index.unwrap_or(usize::MAX));
            if let Some(v) = name {
                p.track_mut(id).unwrap().name = v;
            }
            r = json!({"track_id":id});
        }
        SetTrack {
            id,
            name,
            on,
            solo,
            locked,
            gain,
            duck,
            speech,
        } => {
            let t = p.track_mut(id).ok_or("Unknown track ID")?;
            if let Some(v) = name {
                t.name = v;
            }
            if let Some(v) = on {
                t.on = v;
            }
            if let Some(v) = solo {
                t.solo = v;
            }
            if let Some(v) = locked {
                t.locked = v;
            }
            if let Some(v) = gain {
                t.gain = v;
            }
            if let Some(v) = duck {
                t.duck = v;
            }
            if let Some(v) = speech {
                t.speech = v;
            }
        }
        MoveTrack { id, index } => {
            let list = if p.pictures.iter().any(|t| t.id == id) {
                &mut p.pictures
            } else {
                &mut p.sounds
            };
            let i = list
                .iter()
                .position(|t| t.id == id)
                .ok_or("Unknown track ID")?;
            if list[i].locked {
                return Err("Track locked".into());
            }
            if index >= list.len() {
                return Err("Track index out of range".into());
            }
            let t = list.remove(i);
            list.insert(index, t);
        }
        RemoveTrack { id, allow_nonempty } => {
            let t = p.track(id).ok_or("Unknown track ID")?;
            if t.locked || (!allow_nonempty && !t.clips.is_empty()) {
                return Err("Track locked or nonempty; explicitly allow deletion".into());
            }
            p.remove_track(id);
        }
        PlaceMedia {
            media_id,
            at,
            track_id,
            source_start,
            source_end,
        } => {
            let m = p.media(media_id).ok_or("Unknown media ID")?;
            track(p, track_id, m.kind == MediaKind::Sound)?;
            let range = match (source_start, source_end) {
                (None, None) => None,
                (Some(a), Some(b)) => {
                    let (a, b) = interval(a, b)?;
                    if m.endless() || b > m.long {
                        return Err("Source range exceeds media or applies to a still".into());
                    }
                    Some((a, b))
                }
                _ => return Err("Both source_start and source_end required".into()),
            };
            let ids = p.add_file(media_id, time(at)?, track_id, range);
            if ids.is_empty() {
                return Err("Media did not produce any clips".into());
            }
            r = json!({"clip_ids":ids});
        }
        RemoveMedia { media_id } => {
            if p.media(media_id).is_none() || p.uses(media_id) > 0 {
                return Err("Media is missing or in use".into());
            }
            p.media.retain(|m| m.id != media_id);
        }
        AddText {
            at,
            duration,
            track_id,
            text,
            font,
            size,
            color,
            x,
            y,
        } => {
            let mut t = Text {
                s: text,
                ..Default::default()
            };
            if let Some(v) = font {
                t.font = v;
            }
            if let Some(v) = size {
                t.size = v;
            }
            if let Some(v) = color {
                t.color = v;
            }
            r = add(p, What::Text(Arc::new(t)), at, duration, track_id, (x, y))?;
        }
        AddShape {
            at,
            duration,
            track_id,
            figure,
            fill,
            width,
            height,
            x,
            y,
        } => {
            let mut s = Shape::new(figure);
            if let Some(v) = fill {
                s.fill = v;
            }
            if let Some(v) = width {
                s.w = v.into();
            }
            if let Some(v) = height {
                s.h = v.into();
            }
            r = add(p, What::Shape(s), at, duration, track_id, (x, y))?;
        }
        AddAdjustment {
            at,
            duration,
            track_id,
        } => r = add(p, What::Adjust, at, duration, track_id, (None, None))?,
        AddKeys {
            at,
            duration,
            track_id,
            media_id,
            style,
        } => {
            r = add(
                p,
                What::Keys {
                    media: media_id,
                    style: style.unwrap_or(0),
                },
                at,
                duration,
                track_id,
                (None, None),
            )?
        }
        SetClip {
            id,
            name,
            color,
            on,
            source_start,
            reverse,
            preserve_pitch,
            blend,
            smear,
            hard,
            text,
            shape,
            fade_in,
            fade_out,
            enter,
            leave,
            clear_enter,
            clear_leave,
        } => {
            let c = clip(p, id)?;
            if let Some(v) = name {
                c.name = v;
            }
            if let Some(v) = color {
                c.color = v;
            }
            if let Some(v) = on {
                c.on = v;
            }
            if let Some(v) = source_start {
                c.from = time(v)?;
            }
            if let Some(v) = reverse {
                c.back = v;
            }
            if let Some(v) = preserve_pitch {
                c.pitch = v;
            }
            if let Some(v) = blend {
                c.blend = v;
            }
            if let Some(v) = smear {
                c.smear = v;
            }
            if let Some(v) = hard {
                c.hard = v;
            }
            if let Some(v) = text {
                if !matches!(c.what, What::Text(_)) {
                    return Err("Not a text clip".into());
                }
                c.what = What::Text(Arc::new(v));
            }
            if let Some(v) = shape {
                if !matches!(c.what, What::Shape(_)) {
                    return Err("Not a shape clip".into());
                }
                c.what = What::Shape(v);
            }
            if let Some(v) = fade_in {
                c.tone.rise = time(v)?;
            }
            if let Some(v) = fade_out {
                c.tone.fall = time(v)?;
            }
            if clear_enter {
                c.enter = None;
            } else if enter.is_some() {
                c.enter = enter;
            }
            if clear_leave {
                c.leave = None;
            } else if leave.is_some() {
                c.leave = leave;
            }
        }
        SetAnimation {
            id,
            property,
            animation,
            effect_id,
            mask_id,
            parameter,
        } => {
            let c = clip(p, id)?;
            let prop = prop(&property, effect_id, mask_id, parameter)?;
            if !c.props().contains(&prop) {
                return Err("Property not available for this clip".into());
            }
            *c.anim_mut(prop).ok_or("Property not available")? = animation;
        }
        AddEffect {
            id,
            kind,
            audio,
            parameters,
            text,
        } => {
            let new = p.id();
            let c = clip(p, id)?;
            if audio != c.is_sound() {
                return Err("Effect track kind mismatch".into());
            }
            let mut f = Fx::new(new, &kind);
            if let Some(v) = parameters {
                f.p = v;
            }
            if let Some(v) = text {
                f.text = v;
            }
            if audio {
                c.tone.fx.push(f);
            } else {
                c.fx.push(f);
            }
            r = json!({"effect_id":new});
        }
        SetEffect {
            id,
            effect_id,
            on,
            parameters,
            text,
        } => {
            let c = clip(p, id)?;
            let f =
                c.fx.iter_mut()
                    .chain(&mut c.tone.fx)
                    .find(|f| f.id == effect_id)
                    .ok_or("Unknown effect ID")?;
            if let Some(v) = on {
                f.on = v;
            }
            if let Some(v) = parameters {
                f.p = v;
            }
            if let Some(v) = text {
                f.text = v;
            }
        }
        RemoveEffect { id, effect_id } => {
            let c = clip(p, id)?;
            let n = c.fx.len() + c.tone.fx.len();
            c.fx.retain(|f| f.id != effect_id);
            c.tone.fx.retain(|f| f.id != effect_id);
            if n == c.fx.len() + c.tone.fx.len() {
                return Err("Unknown effect ID".into());
            }
        }
        MoveEffect {
            id,
            effect_id,
            index,
        } => {
            let c = clip(p, id)?;
            let l = if c.is_sound() {
                &mut c.tone.fx
            } else {
                &mut c.fx
            };
            let i = l
                .iter()
                .position(|f| f.id == effect_id)
                .ok_or("Unknown effect ID")?;
            if index >= l.len() {
                return Err("Effect index out of range".into());
            }
            let f = l.remove(i);
            l.insert(index, f);
        }
        AddMask {
            id,
            kind,
            x,
            y,
            width,
            height,
            turn,
            soft,
            round,
            invert,
            points,
            rides,
        } => {
            let n = p.id();
            let c = clip(p, id)?;
            if c.is_sound() {
                return Err("Masks require a picture clip".into());
            }
            c.masks.push(Mask {
                id: n,
                kind,
                x: x.unwrap_or(0.0.into()),
                y: y.unwrap_or(0.0.into()),
                w: width.unwrap_or(0.5.into()),
                h: height.unwrap_or(0.5.into()),
                turn: turn.unwrap_or(0.0.into()),
                soft: soft.unwrap_or(0.0.into()),
                round: round.unwrap_or(0.0.into()),
                not: invert.unwrap_or(false),
                points: points.unwrap_or_default(),
                rides: rides.unwrap_or(true),
            });
            r = json!({"mask_id":n});
        }
        RemoveMask { id, mask_id } => {
            let c = clip(p, id)?;
            let n = c.masks.len();
            c.masks.retain(|m| m.id != mask_id);
            if n == c.masks.len() {
                return Err("Unknown mask ID".into());
            }
        }
        SetMask {
            id,
            mask_id,
            invert,
            points,
            rides,
        } => {
            let m = clip(p, id)?
                .masks
                .iter_mut()
                .find(|m| m.id == mask_id)
                .ok_or("Unknown mask ID")?;
            if let Some(v) = invert {
                m.not = v;
            }
            if let Some(v) = points {
                m.points = v;
            }
            if let Some(v) = rides {
                m.rides = v;
            }
        }
        SetTransition {
            id,
            kind,
            duration,
            parameters,
        } => {
            let new = if let Some(kind) = kind {
                let d = fx::transition(&kind).ok_or("Unknown transition")?;
                Some(Cut {
                    kind,
                    long: span(duration.ok_or("duration required")?)?,
                    p: parameters.unwrap_or_else(|| d.params.iter().map(|p| p.def).collect()),
                })
            } else {
                None
            };
            clip(p, id)?.cut = new;
        }
        Link { ids, unlink } => {
            let ids = selected(p, &ids, true)?;
            if !unlink && ids.len() < 2 {
                return Err("Need at least two clips to link".into());
            }
            let link = if unlink { 0 } else { p.id() };
            for id in ids {
                p.clip_mut(id).unwrap().link = link;
            }
            r = json!({"link_id":link});
        }
        Split { ids, at, linked } => {
            let ids = selected(p, &ids, linked)?;
            let at = time(at)?;
            if ids.iter().any(|id| {
                let c = p.clip(*id).unwrap();
                at - c.at < SHORTEST || c.end() - at < SHORTEST
            }) {
                return Err("Split point must be inside every selected clip".into());
            }
            r = json!({"right_clip_ids":p.split(&ids,at)});
        }
        Move {
            ids,
            delta: d,
            track_offset,
            insert,
            linked,
        } => {
            let ids = selected(p, &ids, linked)?;
            if track_offset.iter().any(|i| i.abs_diff(0) > 64) {
                return Err("Track offset exceeds 64".into());
            }
            p.shove(&ids, delta(d)?, track_offset, insert);
            r = json!({"clip_ids":ids});
        }
        Trim {
            ids,
            left,
            delta: d,
            ripple,
            linked,
        } => {
            let ids = selected(p, &ids, linked)?;
            r = json!({"actual_delta":secs(p.trim(&ids,left,delta(d)?,ripple))});
        }
        Roll {
            left_id,
            right_id,
            delta: d,
        } => {
            selected(p, &[left_id, right_id], false)?;
            if p.track_of(left_id).map(|t| t.id) != p.track_of(right_id).map(|t| t.id)
                || p.clip(left_id).unwrap().end() != p.clip(right_id).unwrap().at
            {
                return Err("Roll requires adjacent clips on same track".into());
            }
            r = json!({"actual_delta":secs(p.roll(left_id,right_id,delta(d)?))});
        }
        Slip {
            ids,
            delta: d,
            linked,
        } => {
            let ids = selected(p, &ids, linked)?;
            r = json!({"actual_delta":secs(p.slip(&ids,delta(d)?))});
        }
        Pace { ids, rate, linked } => {
            let ids = selected(p, &ids, linked)?;
            if !number(rate, 0.05, 100.) {
                return Err("Rate 0.05..100".into());
            }
            p.pace(&ids, rate);
        }
        Duplicate { ids, at, linked } => {
            let ids = selected(p, &ids, linked)?;
            let clips = ids
                .iter()
                .map(|id| {
                    (
                        p.track_of(*id).unwrap().id,
                        (**p.clip(*id).unwrap()).clone(),
                    )
                })
                .collect::<Vec<_>>();
            r = json!({"clip_ids":p.paste(&clips,time(at)?)});
        }
        RemoveClips {
            ids,
            ripple,
            linked,
        } => {
            let ids = selected(p, &ids, linked)?;
            p.remove(&ids, ripple);
        }
        CutRange { start, end } => {
            let (a, b) = interval(start, end)?;
            p.cut_out(a, b);
        }
        OpenGap {
            at,
            duration,
            track_ids,
        } => {
            if track_ids
                .iter()
                .any(|id| p.track(*id).is_none_or(|t| t.locked))
            {
                return Err("Unknown or locked track".into());
            }
            p.open(time(at)?, span(duration)?, &track_ids);
        }
        CloseGap { start, end } => {
            let (a, b) = interval(start, end)?;
            r = json!({"actual_delta":secs(p.close(a,b))});
        }
        AddMarker { at, name, color } => {
            p.marks.push(Mark {
                t: time(at)?,
                name,
                color: color.unwrap_or(0),
            });
            p.marks.sort_by_key(|m| m.t);
        }
        RemoveMarker { index } => {
            if index >= p.marks.len() {
                return Err("Marker index out of range".into());
            }
            p.marks.remove(index);
        }
    }
    validate(p)?;
    Ok(r)
}
