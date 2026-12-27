//! What the app remembers about how somebody likes it.
use crate::i18n::Lang;
use outtake_engine::store;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
    pub fn load() -> Settings { store::load("settings.json") }
    pub fn save(&self) { store::keep("settings.json", self) }
}
