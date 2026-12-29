use crate::{
    edits::{self, Edit},
    paths::{self, Scope},
    worker::{self, Job},
};
use outtake_core::*;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Duration,
};

static SCHEMAS: OnceLock<Vec<Value>> = OnceLock::new();
pub fn catalog_tools() -> &'static [Value] {
    SCHEMAS.get_or_init(|| {
        serde_json::from_str(include_str!("tools_schema.json")).expect("valid built-in MCP catalog")
    })
}
pub fn known_tool(name: &str) -> bool {
    catalog_tools().iter().any(|t| t["name"] == name)
}
fn arg<T: DeserializeOwned>(x: Value) -> Result<T, String> {
    serde_json::from_value(x).map_err(|e| format!("Invalid tool arguments: {e}"))
}
fn bounded_read(p: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let mut v = vec![];
    fs::File::open(p)
        .map_err(|e| e.to_string())?
        .take(cap + 1)
        .read_to_end(&mut v)
        .map_err(|e| e.to_string())?;
    if v.len() as u64 > cap {
        Err("File exceeds limit".into())
    } else {
        Ok(v)
    }
}
fn empty(v: &Value) -> Result<(), String> {
    if v.as_object().is_some_and(|o| o.is_empty()) {
        Ok(())
    } else {
        Err("This tool takes no arguments".into())
    }
}
fn sum(p: &Project) -> Value {
    let track = |t: &Track| json!({"id":t.id,"name":t.name,"enabled":t.on,"solo":t.solo,"locked":t.locked,"clip_count":t.clips.len(),"speech":t.speech});
    json!({"name":p.name,"width":p.w,"height":p.h,"fps":p.fps,"duration_seconds":secs(p.end()),"native_ticks_per_second":SEC,"background":p.back,"clip_count":p.clips().count(),"media_count":p.media.len(),"mark_count":p.marks.len(),"picture_tracks_bottom_to_top":p.pictures.iter().take(128).map(|t|track(t)).collect::<Vec<_>>(),"sound_tracks_top_to_bottom":p.sounds.iter().take(128).map(|t|track(t)).collect::<Vec<_>>()})
}
fn effects() -> Value {
    let defs = |d: &[fx::Def]| {
        d.iter().map(|f|json!({"id":f.id,"name":f.name,"group":f.group,"parameters":f.params.iter().enumerate().map(|(i,p)|json!({"index":i,"name":p.name,"min":p.min,"max":p.max,"default":p.def,"unit":format!("{:?}",p.kind)})).collect::<Vec<_>>()})).collect::<Vec<_>>()
    };
    json!({"visual_effects":defs(fx::EFFECTS),"audio_effects":defs(fx::SOUND_EFFECTS),"transitions":defs(fx::TRANSITIONS),"shapes":Figure::ALL,"blend_modes":Blend::ALL,"moves":moves::Move::CLIP,"easings":Ease::ALL,"mask_kinds":["Box","Oval","Half","Pen"],"fonts":["Archivo Black","Archivo Narrow","Anton","Baloo","Bangers","Be Vietnam","Bungee","Dela Gothic","Lobster","Mona Wide","Montserrat","Patrick Hand","Playfair","VT323"],"position_units":"x/y and shape sizes use heights of the picture; center is 0,0. opacity 0..1; gain in dB; pan -1..1. Animation keys are clip-local ticks at 240000 per second. Effect parameters are zero-based."})
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    name: String,
    width: u32,
    height: u32,
    fps: Fps,
    #[serde(default)]
    discard: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    path: PathBuf,
    #[serde(default)]
    discard: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Close {
    #[serde(default)]
    discard: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Revision {
    expected_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    path: PathBuf,
    expected_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inspect {
    kind: String,
    id: Option<Id>,
    track_id: Option<Id>,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    expected_revision: u64,
    #[serde(default)]
    dry_run: bool,
    operations: Vec<Edit>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileArg {
    path: PathBuf,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    path: PathBuf,
    expected_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Relink {
    media_id: Id,
    path: PathBuf,
    expected_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Audio {
    path: PathBuf,
    stream: usize,
    start: f64,
    end: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaptionImport {
    path: PathBuf,
    expected_revision: u64,
    name: Option<String>,
    font: Option<String>,
    size: Option<f32>,
    y: Option<f32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaptionExport {
    path: PathBuf,
    track_id: Id,
    expected_revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Render {
    path: PathBuf,
    expected_revision: u64,
    kind: String,
    pack: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<Fps>,
    mbit: Option<f32>,
    quality: Option<u8>,
    audio_kbit: Option<u32>,
    start: Option<f64>,
    end: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Helper {
    expected_revision: u64,
    #[serde(default)]
    dry_run: bool,
    kind: String,
    clip_id: Option<Id>,
    at: Option<f64>,
    before_id: Option<Id>,
    after_id: Option<Id>,
    labels: Option<[String; 2]>,
    width: Option<u32>,
    height: Option<u32>,
    clicks: Option<Vec<[f64; 3]>>,
    strength: Option<f32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Analysis {
    path: PathBuf,
    kind: String,
    stream: Option<usize>,
    start: Option<f64>,
    end: Option<f64>,
    below_db: Option<f32>,
    least_seconds: Option<f64>,
    room_seconds: Option<f64>,
    point: Option<[f32; 2]>,
    model: Option<String>,
    language: Option<String>,
}
pub struct Session {
    scope: Scope,
    p: Option<Project>,
    saved: Option<Project>,
    path: Option<PathBuf>,
    revision: u64,
    undo: VecDeque<Project>,
    redo: VecDeque<Project>,
    job: Option<Job>,
    job_revision: u64,
    last_render: Option<Value>,
    previews: HashSet<PathBuf>,
}
impl Session {
    pub fn new(scope: Scope) -> Self {
        Self {
            scope,
            p: None,
            saved: None,
            path: None,
            revision: 0,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            job: None,
            job_revision: 0,
            last_render: None,
            previews: HashSet::new(),
        }
    }
    fn project(&self) -> Result<&Project, String> {
        self.p
            .as_ref()
            .ok_or("Create or open a project first".into())
    }
    fn check(&self, r: u64) -> Result<(), String> {
        self.project()?;
        if r != self.revision {
            Err(format!(
                "Stale revision {r}; current revision is {}",
                self.revision
            ))
        } else {
            Ok(())
        }
    }
    fn dirty(&self) -> bool {
        self.p.is_some() && self.p != self.saved
    }
    fn summary(&self) -> Result<Value, String> {
        let mut v = sum(self.project()?);
        v["revision"] = json!(self.revision);
        v["dirty"] = json!(self.dirty());
        v["saved_path"] = json!(self.path);
        v["undo_available"] = json!(!self.undo.is_empty());
        v["redo_available"] = json!(!self.redo.is_empty());
        Ok(v)
    }
    fn guard_replace(&self, discard: bool) -> Result<(), String> {
        if self.dirty() && !discard {
            Err("Unsaved edits: save to a new path or explicitly pass discard:true".into())
        } else if self.job.is_some() {
            Err("A render is active; cancel or finish it before replacing the project".into())
        } else {
            Ok(())
        }
    }
    fn replace(&mut self, p: Project, path: Option<PathBuf>) {
        self.saved = path.as_ref().map(|_| p.clone());
        self.p = Some(p);
        self.path = path;
        self.revision += 1;
        self.undo.clear();
        self.redo.clear();
    }
    fn commit(&mut self, new: Project) -> Result<(), String> {
        edits::validate(&new)?;
        if self.p.as_ref() == Some(&new) {
            return Ok(());
        }
        if let Some(old) = self.p.replace(new) {
            push(&mut self.undo, old);
        }
        self.redo.clear();
        self.revision += 1;
        Ok(())
    }
    fn probe(&self, path: &Path) -> Result<Media, String> {
        let path = self.scope.existing(path)?;
        let v = worker::direct(
            &self.scope.roots()[0],
            &json!({"op":"probe","path":path}),
            Duration::from_secs(30),
        )?;
        let mut m: Media = arg(v["media"].clone())?;
        // Do not trust a decoder's sidecar path. It must be a scoped existing file.
        m.path = path.to_string_lossy().into_owned();
        if let Some(take) = m.take.take() {
            if let Ok(take) = self.scope.existing(take) {
                m.take = Some(take.to_string_lossy().into_owned());
            }
        }
        Ok(m)
    }
    fn resolve(&self, p: &mut Project, base: &Path) {
        for m in &mut p.media {
            let path = Path::new(&m.path);
            let near = base.join(&m.near);
            let local = base.join(path.file_name().unwrap_or_default());
            let direct = if path.is_absolute() {
                path.to_path_buf()
            } else {
                base.join(path)
            };
            if let Some(path) = [direct, near, local]
                .iter()
                .find_map(|p| self.scope.existing(p).ok())
            {
                let m = Arc::make_mut(m);
                m.path = path.to_string_lossy().into_owned();
                if let Some(t) = m.take.clone() {
                    let old = PathBuf::from(t);
                    m.take = [old, path.with_extension("notes")]
                        .iter()
                        .find_map(|p| self.scope.existing(p).ok())
                        .map(|p| p.to_string_lossy().into_owned())
                        .or(m.take.clone());
                }
            }
        }
    }
    fn canonical_media(&self, p: &Project) -> Result<Project, String> {
        let mut p = p.clone();
        for m in &mut p.media {
            let m = Arc::make_mut(m);
            m.path = self.scope.existing(&m.path)?.to_string_lossy().into_owned();
            if let Some(t) = &m.take {
                m.take = Some(self.scope.existing(t)?.to_string_lossy().into_owned());
            }
        }
        let ids = p.clips().map(|c| c.id).collect::<Vec<_>>();
        for id in ids {
            let c = p.clip_mut(id).unwrap();
            for f in &mut c.fx {
                if f.kind == "lut" && !f.text.is_empty() {
                    f.text = self.scope.existing(&f.text)?.to_string_lossy().into_owned();
                }
            }
        }
        Ok(p)
    }
    pub fn call(&mut self, name: &str, args: Value) -> Result<Value, String> {
        match name {
            "app_info" => {
                empty(&args)?;
                let media = std::env::current_exe()
                    .map_err(|e| e.to_string())?
                    .with_file_name(if cfg!(windows) {
                        "outtake-mcp-media.exe"
                    } else {
                        "outtake-mcp-media"
                    })
                    .is_file();
                Ok(
                    json!({"version":env!("CARGO_PKG_VERSION"),"roots":self.scope.roots(),"native_media_worker_installed":media,"transport":"stdio","devices":"never opened by MCP; no recording or live GUI control","time_units":"seconds (native project fields use 240000 ticks/s)","workflow":["project_create/open","project_summary/inspect","asset_import","edit_batch dry_run then apply","project_validate","render_start/status + read_preview","project_save new filename"],"safety":"No overwrite, source file deletion, automatic model download, or network service. Scope restricts referenced files; it is not an OS sandbox."}),
                )
            }
            "effect_catalog" => {
                empty(&args)?;
                Ok(effects())
            }
            "project_create" => {
                let a: Create = arg(args)?;
                self.guard_replace(a.discard)?;
                let p = Project::new(&a.name, a.width, a.height, a.fps);
                edits::validate(&p)?;
                self.replace(p, None);
                self.summary()
            }
            "project_open" => {
                let a: Open = arg(args)?;
                self.guard_replace(a.discard)?;
                let path = self.scope.existing(a.path)?;
                paths::project_path(&path)?;
                let bytes = bounded_read(&path, 32 * 1024 * 1024)?;
                // Validate raw native structure before it can enter any timeline arithmetic.
                let mut p: Project = serde_json::from_slice(&bytes)
                    .map_err(|e| format!("Invalid native project: {e}"))?;
                edits::validate(&p)?;
                self.resolve(&mut p, path.parent().unwrap());
                self.replace(p, Some(path));
                self.summary()
            }
            "project_summary" => {
                empty(&args)?;
                self.summary()
            }
            "project_inspect" => {
                let a: Inspect = arg(args)?;
                self.inspect(a)
            }
            "project_validate" => {
                empty(&args)?;
                self.validate()
            }
            "project_save" => {
                let a: Save = arg(args)?;
                self.check(a.expected_revision)?;
                let path = self.scope.destination(a.path)?;
                paths::project_path(&path)?;
                let mut p = self.project()?.clone();
                let dir = path.parent().unwrap();
                for m in &mut p.media {
                    let near = Path::new(&m.path)
                        .strip_prefix(dir)
                        .ok()
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_default();
                    Arc::make_mut(m).near = near;
                }
                let data = serde_json::to_vec_pretty(&p).map_err(|e| e.to_string())?;
                paths::save_new(&path, &data)?;
                self.saved = self.p.clone();
                self.path = Some(path);
                self.summary()
            }
            "project_close" => {
                let a: Close = arg(args)?;
                if self.dirty() && !a.discard {
                    return Err("Unsaved edits: save first or explicitly discard".into());
                }
                self.job = None;
                self.p = None;
                self.saved = None;
                self.path = None;
                self.undo.clear();
                self.redo.clear();
                self.revision += 1;
                Ok(json!({"closed":true,"revision":self.revision}))
            }
            "edit_batch" => {
                let a: Batch = arg(args)?;
                self.check(a.expected_revision)?;
                if a.operations.is_empty() || a.operations.len() > 128 {
                    return Err("Provide 1..128 edit operations".into());
                }
                let mut p = self.project()?.clone();
                let mut results = vec![];
                // A single malformed command cannot commit earlier edits in this batch.
                for (i, op) in a.operations.into_iter().enumerate() {
                    results.push(
                        edits::apply(&mut p, op)
                            .map_err(|e| format!("Operation {}: {e}", i + 1))?,
                    );
                }
                let predicted = sum(&p);
                if !a.dry_run {
                    self.commit(p)?;
                }
                Ok(
                    json!({"dry_run":a.dry_run,"revision":self.revision,"results":results,"project":predicted}),
                )
            }
            "undo" | "redo" => {
                let a: Revision = arg(args)?;
                self.check(a.expected_revision)?;
                let (from, to) = if name == "undo" {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                let next = from.pop_back().ok_or("No history in that direction")?;
                if let Some(old) = self.p.replace(next) {
                    push(to, old);
                }
                self.revision += 1;
                self.summary()
            }
            "asset_probe" => {
                let a: FileArg = arg(args)?;
                Ok(json!({"media":self.probe(&a.path)?}))
            }
            "asset_import" => {
                let a: Import = arg(args)?;
                self.check(a.expected_revision)?;
                let m = self.probe(&a.path)?;
                let mut p = self.project()?.clone();
                let id = p.add_media(m);
                self.commit(p)?;
                Ok(
                    json!({"media_id":id,"revision":self.revision,"media":self.project()?.media(id)}),
                )
            }
            "asset_relink" => {
                let a: Relink = arg(args)?;
                self.check(a.expected_revision)?;
                let mut m = self.probe(&a.path)?;
                let mut p = self.project()?.clone();
                let old = p.media_mut(a.media_id).ok_or("Unknown media ID")?;
                if old.kind != m.kind {
                    return Err("Replacement media kind differs".into());
                }
                m.id = a.media_id;
                *old = m;
                self.commit(p)?;
                Ok(json!({"media_id":a.media_id,"revision":self.revision}))
            }
            "audio_analyze" => {
                let a: Audio = arg(args)?;
                let p = self.scope.existing(a.path)?;
                let start = edits::time(a.start)?;
                let end = edits::time(a.end)?;
                if end <= start || end - start > 120 * SEC {
                    return Err("Analysis range must be 0..120 seconds".into());
                }
                worker::direct(
                    &self.scope.roots()[0],
                    &json!({"op":"audio_analyze","path":p,"stream":a.stream,"start":a.start,"end":a.end}),
                    Duration::from_secs(90),
                )
            }
            "caption_import" => {
                let a: CaptionImport = arg(args)?;
                self.check(a.expected_revision)?;
                let path = self.scope.existing(a.path)?;
                if !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("srt"))
                {
                    return Err("Expected .srt".into());
                }
                let v = worker::direct(
                    &self.scope.roots()[0],
                    &json!({"op":"srt_read","path":path}),
                    Duration::from_secs(30),
                )?;
                let lines: Vec<Vec<Word>> = arg(v["lines"].clone())?;
                if lines.is_empty() || lines.len() > 10000 {
                    return Err("No usable SRT cues or too many cues".into());
                }
                let mut p = self.project()?.clone();
                let track = p.add_track(false, usize::MAX);
                p.track_mut(track).unwrap().name = a.name.unwrap_or("Subtitles".into());
                let mut ids = vec![];
                // Preserve cue timing and native per-word times; no replacement of existing subtitles.
                let mut previous = 0;
                for words in lines {
                    if words.is_empty() {
                        continue;
                    }
                    let at = words[0].from;
                    let end = words.last().unwrap().to;
                    if at < previous || end.checked_sub(at).is_none_or(|n| n < SHORTEST) {
                        return Err("Overlapping/invalid subtitle cues; repair SRT first".into());
                    }
                    previous = end;
                    let mut t = Text {
                        s: words
                            .iter()
                            .map(|w| w.s.as_str())
                            .collect::<Vec<_>>()
                            .join(" "),
                        size: a.size.unwrap_or(0.06),
                        ..Default::default()
                    };
                    if let Some(font) = &a.font {
                        t.font = font.clone();
                    }
                    t.words = words
                        .into_iter()
                        .map(|w| Word {
                            from: w.from - at,
                            to: w.to - at,
                            ..w
                        })
                        .collect();
                    let id = p.id();
                    let mut c = Clip::new(id, What::Text(Arc::new(t)), at, end - at);
                    c.place.y = a.y.unwrap_or(0.36).into();
                    p.lay(c, Some(track));
                    ids.push(id);
                }
                self.commit(p)?;
                Ok(json!({"revision":self.revision,"track_id":track,"clip_ids":ids}))
            }
            "caption_export" => {
                let a: CaptionExport = arg(args)?;
                self.check(a.expected_revision)?;
                let p = self.project()?;
                let t = p.track(a.track_id).ok_or("Unknown track")?;
                let mut s = String::new();
                let time = |x: T| {
                    let m = us(x) / 1000;
                    format!(
                        "{:02}:{:02}:{:02},{:03}",
                        m / 3600000,
                        m / 60000 % 60,
                        m / 1000 % 60,
                        m % 1000
                    )
                };
                let mut n = 0;
                for c in &t.clips {
                    if let What::Text(x) = &c.what {
                        n += 1;
                        s += &format!(
                            "{n}\n{} --> {}\n{}\n\n",
                            time(c.at),
                            time(c.end()),
                            x.s.trim()
                        );
                    }
                }
                if n == 0 {
                    return Err("No text clips in track".into());
                }
                let path = self.scope.destination(a.path)?;
                if !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("srt"))
                {
                    return Err("Expected .srt output".into());
                }
                paths::save_new(&path, s.as_bytes())?;
                Ok(json!({"path":path,"cue_count":n}))
            }
            "timeline_helper" => {
                let a: Helper = arg(args)?;
                self.check(a.expected_revision)?;
                let p = self.project()?;
                let need_clip = |id: Option<Id>| -> Result<Id, String> {
                    let id = id.ok_or("Clip ID required")?;
                    let c = p.clip(id).ok_or("Unknown clip ID")?;
                    if c.is_sound()
                        || p.tied(&[id])
                            .iter()
                            .any(|i| p.track_of(*i).is_some_and(|t| t.locked))
                    {
                        return Err(
                            "Helper requires unlocked picture clip and linked tracks".into()
                        );
                    }
                    Ok(id)
                };
                let request = match a.kind.as_str() {
                    "punch" => {
                        let id = need_clip(a.clip_id)?;
                        let at = edits::time(a.at.ok_or("at required")?)?;
                        if at >= p.clip(id).unwrap().long {
                            return Err("Punch time outside clip".into());
                        }
                        json!({"kind":"punch","clip_id":id,"at":at})
                    }
                    "compare" => {
                        let b = need_clip(a.before_id)?;
                        let n = need_clip(a.after_id)?;
                        if b == n {
                            return Err("Two different clips required".into());
                        }
                        json!({"kind":"compare","before_id":b,"after_id":n,"labels":a.labels.unwrap_or(["Before".into(),"After".into()])})
                    }
                    "reshape" => {
                        let w = a.width.ok_or("width required")?;
                        let h = a.height.ok_or("height required")?;
                        if !(16..=8192).contains(&w)
                            || !(16..=8192).contains(&h)
                            || w % 2 != 0
                            || h % 2 != 0
                            || p.pictures.iter().any(|t| t.locked)
                        {
                            return Err("Invalid dimensions or locked picture track".into());
                        }
                        json!({"kind":"reshape","width":w,"height":h})
                    }
                    "zoom_to" => {
                        let id = need_clip(a.clip_id)?;
                        let clicks = a.clicks.ok_or("clicks required")?;
                        let strength = a.strength.unwrap_or(0.5);
                        if clicks.is_empty()
                            || clicks.len() > 1000
                            || !(0.0..=3.0).contains(&strength)
                            || clicks.iter().any(|c| {
                                !c.iter().all(|v| v.is_finite())
                                    || !(0.0..=1.0).contains(&c[1])
                                    || !(0.0..=1.0).contains(&c[2])
                                    || c[0] < 0.0
                                    || c[0] >= secs(p.clip(id).unwrap().long)
                            })
                        {
                            return Err("Invalid click positions, times or strength".into());
                        }
                        json!({"kind":"zoom_to","clip_id":id,"clicks":clicks,"strength":strength})
                    }
                    _ => return Err("Unknown timeline helper".into()),
                };
                let result = worker::direct(
                    &self.scope.roots()[0],
                    &json!({"op":"helper","project":p,"helper":request}),
                    Duration::from_secs(30),
                )?;
                let p: Project = arg(result["project"].clone())?;
                edits::validate(&p)?;
                let predicted = sum(&p);
                if !a.dry_run {
                    self.commit(p)?;
                }
                Ok(
                    json!({"revision":self.revision,"dry_run":a.dry_run,"project":predicted,"result":result["result"]}),
                )
            }
            "media_analysis_start" => {
                let a: Analysis = arg(args)?;
                if self.job.is_some() {
                    return Err("An analysis or render is already active".into());
                }
                let path = self.scope.existing(a.path)?;
                let m = self.probe(&path)?;
                let start = a.start.unwrap_or(0.0);
                let end = a.end.unwrap_or(secs(m.long));
                let (s, e) = (edits::time(start)?, edits::time(end)?);
                if e <= s || e > m.long || e - s > 600 * SEC {
                    return Err(
                        "Analysis duration must be positive, within media and at most 10 minutes"
                            .into(),
                    );
                }
                let stream = a.stream.unwrap_or(0);
                if ["silence", "beats", "transcribe"].contains(&a.kind.as_str())
                    && !m.sounds.iter().any(|x| x.stream == stream)
                {
                    return Err("Unknown audio stream; inspect asset_probe".into());
                }
                if ["silence", "beats"].contains(&a.kind.as_str())
                    && (start != 0.0 || end != secs(m.long) || m.long > 600 * SEC)
                {
                    return Err(
                        "Native silence/beat detector needs a whole source of at most 10 minutes"
                            .into(),
                    );
                }
                if ["motion", "track"].contains(&a.kind.as_str()) && m.kind != MediaKind::Film {
                    return Err("A video asset is required".into());
                }
                if !["silence", "beats", "motion", "track", "transcribe"].contains(&a.kind.as_str())
                {
                    return Err("Unknown analysis kind".into());
                }
                let below = a.below_db.unwrap_or(-45.);
                let least = a.least_seconds.unwrap_or(0.5);
                let room = a.room_seconds.unwrap_or(0.12);
                let point = a.point.unwrap_or([0.5, 0.5]);
                let language = a.language.unwrap_or("auto".into());
                if !(-100.0..=0.0).contains(&below)
                    || !(0.02..=120.0).contains(&least)
                    || !(0.0..=5.0).contains(&room)
                    || point.iter().any(|v| !(0.0..=1.0).contains(v))
                    || !["en", "vi", "auto"].contains(&language.as_str())
                {
                    return Err("Invalid analysis settings".into());
                }
                self.job = Some(Job::start(
                    &std::env::temp_dir(),
                    &json!({"op":"analysis","kind":a.kind,"path":path,"stream":stream,"start":start,"end":end,"below_db":below,"least_seconds":least,"room_seconds":room,"point":point,"model":a.model,"language":language}),
                    None,
                    Duration::from_secs(900),
                )?);
                self.job_revision = self.revision;
                self.last_render = None;
                Ok(json!({"state":"running","note":"Poll render_status or render_cancel"}))
            }
            "render_start" => {
                let a: Render = arg(args)?;
                self.start_render(a)
            }
            "render_status" => {
                empty(&args)?;
                self.poll_render()
            }
            "render_cancel" => {
                empty(&args)?;
                if self.job.take().is_none() {
                    return Err("No active render".into());
                }
                self.last_render = Some(json!({"state":"cancelled"}));
                Ok(json!({"state":"cancelled"}))
            }
            "read_preview" => {
                let a: FileArg = arg(args)?;
                let p = self.scope.existing(a.path)?;
                if !self.previews.contains(&p) {
                    return Err(
                        "Only completed PNG renders from this MCP session can be returned".into(),
                    );
                }
                let d = bounded_read(&p, 3 * 1024 * 1024)?;
                if !d.starts_with(b"\x89PNG\r\n\x1a\n") {
                    return Err("Not a PNG".into());
                }
                Ok(json!({"path":p,"bytes":d.len(),"__image":worker::encode_base64(&d)}))
            }
            _ => Err("Unknown tool".into()),
        }
    }
    fn inspect(&self, a: Inspect) -> Result<Value, String> {
        let p = self.project()?;
        let limit = a.limit.unwrap_or(40);
        if !(1..=100).contains(&limit) {
            return Err("Limit 1..100".into());
        }
        let clip_short = |c: &Clip, t: Id| json!({"id":c.id,"track_id":t,"name":c.name,"at":secs(c.at),"duration":secs(c.long),"source_start":secs(c.from),"type":match c.what{What::Film{..}=>"film",What::Sound{..}=>"sound",What::Text(_)=>"text",What::Shape(_)=>"shape",What::Image{..}=>"image",What::Adjust=>"adjustment",What::Keys{..}=>"keys"},"media_id":c.what.media(),"link":c.link,"enabled":c.on,"effects":c.fx.len()+c.tone.fx.len(),"masks":c.masks.len(),"key_count":c.props().iter().filter_map(|p|c.anim(*p)).map(|a|a.keys.len()).sum::<usize>()});
        let native = match a.kind.as_str() {
            "clip" => Some(json!(
                p.clip(a.id.ok_or("id required")?).ok_or("Unknown clip")?
            )),
            "track" => {
                let t = p.track(a.id.ok_or("id required")?).ok_or("Unknown track")?;
                Some(
                    json!({"id":t.id,"name":t.name,"on":t.on,"solo":t.solo,"locked":t.locked,"gain":t.gain,"duck":t.duck,"speech":t.speech,"clip_count":t.clips.len()}),
                )
            }
            "asset" => Some(json!(
                p.media(a.id.ok_or("id required")?).ok_or("Unknown media")?
            )),
            _ => None,
        };
        if let Some(v) = native {
            let size = serde_json::to_vec(&v).map_err(|e| e.to_string())?.len();
            if size > 1024 * 1024 {
                return Err("Native detail exceeds 1 MiB".into());
            }
            return Ok(json!({"revision":self.revision,"native_ticks_per_second":SEC,"object":v}));
        }
        let (n,rows)=match a.kind.as_str(){
            "clips"=>{if a.track_id.is_some_and(|id|p.track(id).is_none()){return Err("Unknown track".into());}let iter=p.tracks().filter(|t|a.track_id.is_none_or(|id|id==t.id)).flat_map(|t|t.clips.iter().map(|c|(t.id,c)));let n=p.tracks().filter(|t|a.track_id.is_none_or(|id|id==t.id)).map(|t|t.clips.len()).sum();(n,iter.skip(a.offset).take(limit).map(|(id,c)|clip_short(c,id)).collect::<Vec<_>>())},
            "tracks"=>{let iter=p.tracks();let total=p.pictures.len()+p.sounds.len();(total,iter.skip(a.offset).take(limit).map(|t|json!({"id":t.id,"name":t.name,"sound":p.sounds.iter().any(|s|s.id==t.id),"clip_count":t.clips.len(),"locked":t.locked,"on":t.on,"solo":t.solo})).collect())},
            "media"=>(p.media.len(),p.media.iter().skip(a.offset).take(limit).map(|m|json!({"id":m.id,"name":m.name(),"kind":m.kind,"duration":secs(m.long),"width":m.w,"height":m.h,"codec":m.codec,"streams":m.sounds.len(),"path":m.path})).collect()),
            "marks"=>(p.marks.len(),p.marks.iter().enumerate().skip(a.offset).take(limit).map(|(i,m)|json!({"index":i,"at":secs(m.t),"name":m.name,"color":m.color})).collect()),
            _=>return Err("Unknown inspect kind".into())};
        let next = a.offset.saturating_add(rows.len());
        Ok(
            json!({"revision":self.revision,"offset":a.offset,"total":n,"next_offset":if next<n{Some(next)}else{None},"items":rows}),
        )
    }
    fn validate(&self) -> Result<Value, String> {
        let p = self.project()?;
        edits::validate(p)?;
        let mut warnings = vec![];
        let mut issue_count = 0;
        for m in &p.media {
            for (kind, path) in std::iter::once(("media", m.path.as_str()))
                .chain(m.take.as_deref().map(|p| ("recording notes", p)))
            {
                if let Err(e) = self.scope.existing(path) {
                    issue_count += 1;
                    if warnings.len() < 100 {
                        warnings.push(json!({"type":"asset_unavailable","media_id":m.id,"role":kind,"message":e}));
                    }
                }
            }
        }
        for c in p.clips() {
            for f in &c.fx {
                if f.kind == "lut" && !f.text.is_empty() && self.scope.existing(&f.text).is_err() {
                    issue_count += 1;
                    if warnings.len() < 100 {
                        warnings.push(
                            json!({"type":"lut_unavailable","clip_id":c.id,"effect_id":f.id}),
                        );
                    }
                }
            }
        }
        let mut intervals = p
            .pictures
            .iter()
            .filter(|t| p.plays(t))
            .flat_map(|t| {
                t.clips
                    .iter()
                    .filter(|c| c.on && !matches!(c.what, What::Adjust))
                    .map(|c| (c.at, c.end()))
            })
            .collect::<Vec<_>>();
        intervals.sort_unstable();
        let mut end = 0;
        let mut uncovered = vec![];
        for (a, b) in intervals {
            if a > end && uncovered.len() < 100 {
                uncovered.push([secs(end), secs(a)]);
            }
            end = end.max(b);
        }
        if end < p.end() && uncovered.len() < 100 {
            uncovered.push([secs(end), secs(p.end())]);
        }
        Ok(
            json!({"revision":self.revision,"structurally_valid":true,"asset_warnings_total":issue_count,"warnings":warnings,"uncovered_picture_ranges_seconds":uncovered,"audible_tracks":p.sounds.iter().filter(|t|p.plays(t)&&t.clips.iter().any(|c|c.on)).count(),"duration_seconds":secs(p.end()),"note":"Uncovered ranges may be intentional background. Inspect PNG preview and listen to audio before final export."}),
        )
    }
    fn start_render(&mut self, a: Render) -> Result<Value, String> {
        self.check(a.expected_revision)?;
        if self.job.is_some() {
            return Err("A render is already active; poll or cancel it".into());
        }
        let path = self.scope.destination(a.path)?;
        let ext = match a.kind.as_str() {
            "Film" => "mp4",
            "Gif" => "gif",
            "Sound" => "wav",
            "Picture" => "png",
            _ => return Err("Unknown render kind".into()),
        };
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        {
            return Err(format!("Render kind {} needs .{ext}", a.kind));
        }
        let p = self.canonical_media(self.project()?)?;
        let w = a.width.unwrap_or(p.w);
        let h = a.height.unwrap_or(p.h);
        let fps = a.fps.unwrap_or(p.fps);
        let pack = a.pack.unwrap_or("H264".into());
        let mbit = a.mbit.unwrap_or(0.);
        let look = a.quality.unwrap_or(16);
        let kbit = a.audio_kbit.unwrap_or(320);
        if !(16..=8192).contains(&w)
            || !(16..=8192).contains(&h)
            || w % 2 != 0
            || h % 2 != 0
            || fps.n <= 0
            || fps.d <= 0
            || !(1.0..=240.0).contains(&fps.f())
            || !(0.0..=200.0).contains(&mbit)
            || look > 51
            || kbit > 512
            || !["H264", "Hevc", "Av1"].contains(&pack.as_str())
        {
            return Err("Invalid export settings".into());
        }
        let start = edits::time(a.start.unwrap_or(0.))?;
        let end = edits::time(a.end.unwrap_or(secs(p.end())))?;
        if a.kind == "Picture" {
            if start >= p.end() && !(start == 0 && p.end() == 0) {
                return Err("Preview time lies outside project".into());
            }
        } else if start >= end || end > p.end() || end - start > 7200 * SEC {
            return Err("Export range outside project or exceeds 2 hours".into());
        }
        if a.kind == "Gif" && (w.max(h) > 1920 || end - start > 120 * SEC) {
            return Err("GIF maximum 1920px and 120 seconds; use Film for longer exports".into());
        }
        let o = json!({"kind":a.kind,"pack":pack,"w":w,"h":h,"fps":fps,"mbit":mbit,"look":look,"kbit":kbit,"range":[start,end],"path":path});
        let req = json!({"op":"render","project":p,"order":o});
        self.job = Some(Job::start(
            path.parent().unwrap(),
            &req,
            Some(path.clone()),
            Duration::from_secs(7200),
        )?);
        self.job_revision = self.revision;
        self.last_render = None;
        Ok(
            json!({"state":"running","revision":self.job_revision,"path_on_completion":path,"note":"Call render_status until completed, or render_cancel."}),
        )
    }
    fn poll_render(&mut self) -> Result<Value, String> {
        let Some(job) = self.job.as_mut() else {
            return self.last_render.clone().ok_or("No render started".into());
        };
        match job.poll() {
            Ok(None) => Ok(job.progress()),
            Ok(Some(mut result)) => {
                self.job = None;
                result["state"] = json!("completed");
                result["revision"] = json!(self.job_revision);
                if let Some(path) = result["path"].as_str() {
                    if path.to_lowercase().ends_with(".png") {
                        if let Ok(p) = self.scope.existing(path) {
                            self.previews.insert(p);
                        }
                    }
                }
                self.last_render = Some(result.clone());
                Ok(result)
            }
            Err(e) => {
                self.job = None;
                self.last_render = Some(json!({"state":"failed","error":e}));
                Err(e)
            }
        }
    }
}
fn push(history: &mut VecDeque<Project>, p: Project) {
    if history.len() >= 32 {
        history.pop_front();
    }
    history.push_back(p);
}
