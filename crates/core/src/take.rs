//! What was noted beside a recording: marks, where the pointer was, what was pressed. One line of text for each, so that
//! a recording that was cut off loses at most the last one. Times are microseconds from the first picture.
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum Note { Mark(i64), /// Place in the picture, 0 to 1.
    Move(i64, f32, f32), Click(i64, u8, f32, f32), Key(i64, String), /// The keys that are held at this time.
    Size(u32, u32) }
impl Note {
    pub fn line(&self) -> String { let mut s = String::new(); let _ = match self { Note::Mark(t) => write!(s, "mark {t}"), Note::Move(t, x, y) => write!(s, "at {t} {x:.4} {y:.4}"), Note::Click(t, b, x, y) => write!(s, "click {t} {b} {x:.4} {y:.4}"), Note::Key(t, k) => write!(s, "key {t} {k}"), Note::Size(w, h) => write!(s, "size {w} {h}") }; s.push('\n'); s }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Take { pub w: u32, pub h: u32, pub marks: Vec<i64>, pub path: Vec<(i64, f32, f32)>, pub clicks: Vec<(i64, u8, f32, f32)>, pub keys: Vec<(i64, String)> }
impl Take {
    pub fn read(s: &str) -> Take {
        let mut t = Take::default();
        for l in s.lines() {
            let mut w = l.split(' ');
            let kind = w.next().unwrap_or("");
            let mut n = || w.next().and_then(|x| x.parse::<f64>().ok());
            match kind {
                "mark" => if let Some(a) = n() { t.marks.push(a as i64) },
                "at" => if let (Some(a), Some(x), Some(y)) = (n(), n(), n()) { t.path.push((a as i64, x as f32, y as f32)) },
                "click" => if let (Some(a), Some(b), Some(x), Some(y)) = (n(), n(), n(), n()) { t.clicks.push((a as i64, b as u8, x as f32, y as f32)) },
                "key" => if let Some(a) = n() { let k = l.splitn(3, ' ').nth(2).unwrap_or(""); if !k.is_empty() { t.keys.push((a as i64, k.into())) } },
                "size" => if let (Some(a), Some(b)) = (n(), n()) { (t.w, t.h) = (a as u32, b as u32) },
                _ => {}
            }
        }
        t
    }
    /// Where the pointer was, with the steps between two notes filled in.
    pub fn at(&self, us: i64) -> Option<(f32, f32)> {
        let i = self.path.partition_point(|p| p.0 <= us);
        if i == 0 { return self.path.first().map(|p| (p.1, p.2)); }
        let a = self.path[i - 1];
        let Some(b) = self.path.get(i) else { return Some((a.1, a.2)) };
        if b.0 - a.0 > 200_000 { return Some((a.1, a.2)); }
        let u = (us - a.0) as f32 / (b.0 - a.0).max(1) as f32;
        Some((a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u))
    }
    /// The keys that were pressed a moment ago, with their age in seconds.
    pub fn pressed(&self, us: i64) -> Vec<(String, f32)> {
        let i = self.keys.partition_point(|k| k.0 <= us);
        let mut v: Vec<(String, f32)> = vec![];
        for k in self.keys[..i].iter().rev() { let age = (us - k.0) as f32 / 1e6; if age > 1.1 || v.len() == 5 { break; } if v.last().is_some_and(|l| l.0 == k.1) { continue; } v.push((k.1.clone(), age)); }
        v.reverse();
        v
    }
}
