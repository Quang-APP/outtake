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
