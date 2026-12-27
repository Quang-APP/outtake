//! English and Vietnamese. The English words are the key, so the code stays readable;
//! a test makes sure that every one of them has its Vietnamese.
use std::{cell::Cell, collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Lang { #[default] En, Vi }

thread_local!(static NOW: Cell<Lang> = const { Cell::new(Lang::En) });
pub fn set(l: Lang) { NOW.set(l) }
pub fn now() -> Lang { NOW.get() }

pub fn tr(s: &'static str) -> &'static str {
    if now() == Lang::En { return s; }
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| table().collect()).get(s).copied().unwrap_or(s)
}
/// Pairs from vi.txt: a line of English, a line of Vietnamese, an empty line. `\n` stands for a new line.
pub fn table() -> impl Iterator<Item = (&'static str, &'static str)> {
    fn un(s: &'static str) -> &'static str { if s.contains("\\n") { Box::leak(s.replace("\\n", "\n").into_boxed_str()) } else { s } }
    include_str!("vi.txt").split("\n\n").filter_map(|p| p.trim_matches('\n').split_once('\n')).map(|(a, b)| (un(a), un(b)))
}
/// For words that are not known when the app is built, such as parts of a longer text.
pub fn find(s: &str) -> &str {
    if now() == Lang::En { return s; }
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| table().collect()).get(s).copied().unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};
    /// Every word that people can read: those in tr("…"), and the names that other parts hand over.
    fn words() -> BTreeSet<String> {
        let mut all = BTreeSet::new();
        fn walk(d: &std::path::Path, all: &mut BTreeSet<String>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, all); continue; }
                if p.ends_with("i18n.rs") || p.extension().is_none_or(|x| x != "rs") { continue; }
                let s = std::fs::read_to_string(&p).unwrap();
                for a in s.split("tr(\"").skip(1) {
                    let mut o = String::new();
                    let mut c = a.chars();
                    while let Some(x) = c.next() { match x { '"' => break, '\\' => match c.next() { Some('n') => o.push('\n'), Some(x) => o.push(x), None => {} }, x => o.push(x) } }
                    all.insert(o);
                }
            }
        }
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        let mut add = |s: &str| if !s.is_empty() { all.insert(s.to_string()); };
        use outtake_core::{*, fx::*, moves::Move};
        for l in [EFFECTS, TRANSITIONS, SOUND_EFFECTS] { for d in l { add(d.name); add(d.group); for p in d.params { if !p.name.is_empty() { add(p.name); } if let Kind::Pick(l) = p.kind { for n in l.split('|') { add(n); } } } } }
        for m in outtake_sound::made::ALL { add(m.name); add(m.group); }
        for p in outtake_engine::export::PRESETS { add(p.name); add(p.about); }
        for m in Move::CLIP { add(m.name()); }
        
        for b in Blend::ALL { add(b.name()); }
        for f in Figure::ALL { add(f.name()); }
        for e in Ease::ALL { add(crate::edit::timeline::ease_name(e)); }
        for s in crate::edit::bar::SHAPES_OF { add(s.4); }
        for (g, l) in crate::edit::dialogs::KEYS { add(g); for k in *l { add(k.1); } }
        for a in crate::hot::ALL { add(a.1); }
        for a in &crate::plans::ALL { add(a.name); add(a.about); }
        for n in crate::edit::tools::names().into_iter().chain(crate::edit::tools::looks().map(|l| l.0)).chain(crate::still::names()) { add(n); }
        for w in ["There is not enough room on the disk", "The download arrived damaged. Try again.", "The internet can't be reached", "This is not one of the files it can use", "The part that listens is missing. Install the app again.", "The clipboard is busy", "This desktop doesn't take pictures on its clipboard. Save it instead.", "The desktop gave no picture"] { add(w); }
        for s in crate::edit::library::styles() { add(s.0); }
        for w in ["Left", "Right", "Top", "Bottom", "Box", "Circle", "Half", "Fade in", "Fade out", "Media", "Text", "Shapes", "Effects", "Transitions", "Sounds", "Adjustment", "Its effects change everything below it", "Pressed keys", "Shows the keys that were pressed while recording",
            "The microphone is gone", "The microphone can't be opened", "The camera can't be opened", "That moment could not be saved", "The disk is full, so the recording was finished", "The disk is almost full", "New project…", "Open…", "Save as…", "Add files…", "Save this picture", "Export…", "Back to the start", "Record…", "Copy", "Close this gap", "New picture track", "New sound track", "Own curve", "In", "Out", "All shortcuts", "This drawing can't be read", "There is neither picture nor sound in this file", "It broke off", "No camera is connected", "This camera speaks a language I don't know", "The camera is used by another program", "The camera is gone", "The screen gives no picture", "The file could not be written", "nothing was kept yet", "PipeWire is not installed on this computer", "PipeWire did not start", "PipeWire doesn't answer", "The desktop ended it", "This desktop doesn't share its pictures", "That window is gone", "The window was closed", "There is no message bus here", "The desktop gave no answer", "Nobody answered the desktop's question", "The desktop turned it down", "This desktop has no way to record its screen (xdg-desktop-portal is missing)", "The desktop gave no session", "The desktop gave no picture", "The desktop didn't open the door to PipeWire", "Windows doesn't show the screen"] { add(w); }
        all
    }
    #[test]
    fn every_word_has_its_vietnamese() {
        let have: HashSet<&str> = super::table().map(|x| x.0).collect();
        let miss: Vec<String> = words().into_iter().filter(|w| !have.contains(w.as_str())).collect();
        if let Some(f) = std::env::var_os("OUTTAKE_MISSING") { std::fs::write(f, miss.iter().map(|m| m.replace('\n', "\\n")).collect::<Vec<_>>().join("\n")).unwrap(); }
        assert!(miss.is_empty(), "{} words have no Vietnamese: {miss:?}", miss.len());
    }
    #[test]
    fn the_book_is_tidy() { let mut seen = HashSet::new(); for (a, b) in super::table() { assert!(seen.insert(a), "twice: {a}"); assert!(!b.is_empty() && !a.contains('\u{0}')); } }
}
