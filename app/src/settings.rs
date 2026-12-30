//! What the app remembers about how somebody likes it.
use crate::i18n::Lang;
use outtake_engine::store;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang, pub calm: bool, pub large: bool, pub window: Option<[f32; 2]>, pub maximized: bool, pub snap: bool, pub volume: f32, pub mute: bool, pub taste: bool, pub speaker: String,
    /// Films are read by the graphics card.
    pub card: bool, /// The preview: 0 as sharp as the screen, 1 half, 2 a quarter.
    pub coarse: u8, pub library: f32, pub timeline: f32, pub folder: Option<PathBuf>, pub picked: Option<PathBuf>, pub export: String, pub seen: Vec<String>, pub tall: Vec<(u64, u8)>, pub tools: crate::edit::tools::Opts, /// Small copies of large films, made unasked.
    pub light: bool,
}
impl Default for Settings { fn default() -> Self { Settings { lang: Lang::En, calm: false, large: false, window: None, maximized: false, snap: true, volume: 1.0, mute: false, taste: true, speaker: String::new(), card: true, coarse: 0, library: 292.0, timeline: 330.0, folder: None, picked: None, export: "youtube".into(), seen: vec![], tall: vec![], tools: Default::default(), light: true } } }
impl Settings {
    pub fn load() -> Settings { Self::load_from(&store::data().join("settings.json")) }
    fn load_from(path: &Path) -> Settings {
        let mut s = Settings::default();
        match read(path) {
            Ok(Some(Value::Object(fields))) => {
                // A removed enum value or one corrupt field must not reset all other preferences.
                let mut valid = serde_json::to_value(&s).expect("default settings serialize");
                fn accept(valid: &mut Value, s: &mut Settings, path: &[String], item: Value) {
                    let mut cursor = &mut *valid;
                    for key in path { let Some(v) = cursor.get_mut(key) else { return }; cursor = v; }
                    if cursor.is_object() && item.is_object() {
                        for (key, value) in item.as_object().unwrap() {
                            let mut child = path.to_vec(); child.push(key.clone());
                            accept(valid, s, &child, value.clone());
                        }
                    } else {
                        *cursor = item;
                        if let Ok(next) = serde_json::from_value::<Settings>(valid.clone()) { *s = next; }
                        else { *valid = serde_json::to_value(s).expect("valid settings serialize"); }
                    }
                }
                for (name, value) in fields { accept(&mut valid, &mut s, &[name], value); }
            }
            Ok(None) => {}
            Ok(Some(_)) => eprintln!("Outtake settings: expected a JSON object"),
            Err(e) => eprintln!("Outtake settings: {e}"),
        }
        // Clamp legacy/out-of-domain numeric settings before they reach window geometry
        // or a bit shift in the preview; keep unrelated choices unchanged.
        s.volume = s.volume.clamp(0.0, 1.0);
        s.coarse = s.coarse.min(2);
        s.library = s.library.clamp(232.0, 4000.0);
        s.timeline = s.timeline.clamp(150.0, 4000.0);
        if s.window.is_some_and(|w| w.iter().any(|v| !v.is_finite() || *v <= 0.0)) { s.window = None; }
        s
    }
    /// Persist only choices changed by this editor, retaining fields written
    /// by another open editor and unknown fields from newer versions.
    pub fn save_changes(&self, before: &Settings) -> Result<(), String> {
        self.save_changes_to(before, &store::data().join("settings.json"))
    }
    fn save_changes_to(&self, before: &Settings, path: &Path) -> Result<(), String> {
        if self == before { return Ok(()); }
        let dir = path.parent().ok_or("Settings path has no directory")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false)
            .open(dir.join("settings.lock")).map_err(|e| e.to_string())?;
        lock.try_lock().map_err(|e| e.to_string())?;
        let old = serde_json::to_value(before).map_err(|e| e.to_string())?;
        let next = serde_json::to_value(self).map_err(|e| e.to_string())?;
        let mut disk = match read(path)? {
            Some(v @ Value::Object(_)) => v,
            Some(_) => return Err("Settings file is not a JSON object; keeping the original".into()),
            None => old.clone(),
        };
        merge_changes(&old, &next, &mut disk);
        let data = serde_json::to_vec_pretty(&disk).map_err(|e| e.to_string())?;
        store::write(path, &data).map_err(|e| e.to_string())
    }
}

fn read(path: &Path) -> Result<Option<Value>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| format!("Invalid settings: {e}; keeping the original")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn merge_changes(before: &Value, after: &Value, disk: &mut Value) {
    if before == after { return; }
    if let (Some(before), Some(after), Some(disk)) = (before.as_object(), after.as_object(), disk.as_object_mut()) {
        for (key, v) in after {
            if let Some(old) = before.get(key) {
                if old != v { merge_changes(old, v, disk.entry(key.clone()).or_insert_with(|| old.clone())); }
            } else { disk.insert(key.clone(), v.clone()); }
        }
    } else { *disk = after.clone(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn loc() -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        std::env::temp_dir().join(format!("outtake-settings-{}-{}",std::process::id(),N.fetch_add(1,std::sync::atomic::Ordering::Relaxed))).join("settings.json")
    }
    #[test] fn all_preferences_roundtrip_and_stale_editor_does_not_overwrite() {
        let path = loc(); let first = Settings::load_from(&path);
        let mut a=first.clone(); a.lang=Lang::Vi; a.large=true; a.calm=true; a.volume=0.45; a.mute=true; a.taste=false; a.card=false; a.coarse=2; a.snap=false; a.speaker="device".into(); a.library=330.0; a.timeline=290.0; a.maximized=true; a.window=Some([1100.,700.]); a.folder=Some(PathBuf::from("exports")); a.picked=Some(PathBuf::from("imports")); a.export="gif".into(); a.seen=vec!["seen".into()]; a.tall=vec![(5,2)]; a.light=false;
        a.save_changes_to(&first,&path).unwrap(); assert_eq!(Settings::load_from(&path),a);
        let mut b=first.clone(); b.volume=0.2; b.save_changes_to(&first,&path).unwrap();
        a.volume=0.2; assert_eq!(Settings::load_from(&path),a);
        first.save_changes_to(&first,&path).unwrap(); assert_eq!(Settings::load_from(&path),a);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test] fn malformed_field_keeps_language_and_unknown_fields() {
        let path=loc(); std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path,br#"{"lang":"Vi","large":true,"coarse":"old","volume":0.25,"future_field":{"value":12},"tools":{"below":-23.0,"least":false}}"#).unwrap();
        let first=Settings::load_from(&path); assert_eq!(first.lang,Lang::Vi);assert!(first.large);assert_eq!(first.volume,0.25);assert_eq!(first.coarse,0);
        let mut a=first.clone();a.mute=true;a.save_changes_to(&first,&path).unwrap();let v=read(&path).unwrap().unwrap();assert_eq!(v["future_field"]["value"],12);assert_eq!(v["coarse"],"old");assert_eq!(v["mute"],true);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test] fn malformed_file_is_not_overwritten() {
        let path=loc(); std::fs::create_dir_all(path.parent().unwrap()).unwrap();std::fs::write(&path,b"{broken").unwrap();
        let first=Settings::load_from(&path);let mut a=first.clone();a.lang=Lang::Vi;
        assert!(a.save_changes_to(&first,&path).is_err());assert_eq!(std::fs::read(&path).unwrap(),b"{broken");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
