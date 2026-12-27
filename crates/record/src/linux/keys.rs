//! Which keys and buttons are pressed. An X11 desktop tells everyone; Wayland tells nobody, so there it is read from the
//! devices themselves, which only works for people in the group "input".
use crate::Running;
use outtake_core::Note;
use std::{collections::BTreeSet, fs::File, io::Read, os::unix::fs::OpenOptionsExt, sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}}, time::Duration};

/// Whether the devices can be read, for the page that explains it.
pub fn can() -> bool { devices().next().is_some() }
fn devices() -> impl Iterator<Item = File> { std::fs::read_dir("/dev/input").into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("event")).filter_map(|e| std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(e.path()).ok()) }

/// Names of keys as they are printed on them, for the codes that Linux gives them. The same codes, plus 8, are what X11 uses.
pub fn name(code: u16) -> Option<&'static str> {
    Some(match code {
        1 => "Esc", 2 => "1", 3 => "2", 4 => "3", 5 => "4", 6 => "5", 7 => "6", 8 => "7", 9 => "8", 10 => "9", 11 => "0", 12 => "-", 13 => "=", 14 => "Backspace", 15 => "Tab",
        16 => "Q", 17 => "W", 18 => "E", 19 => "R", 20 => "T", 21 => "Y", 22 => "U", 23 => "I", 24 => "O", 25 => "P", 26 => "[", 27 => "]", 28 => "Enter", 29 | 97 => "Ctrl", 30 => "A", 31 => "S", 32 => "D", 33 => "F", 34 => "G", 35 => "H", 36 => "J", 37 => "K", 38 => "L", 39 => ";", 40 => "'", 41 => "`", 42 | 54 => "Shift", 43 => "\\",
        44 => "Z", 45 => "X", 46 => "C", 47 => "V", 48 => "B", 49 => "N", 50 => "M", 51 => ",", 52 => ".", 53 => "/", 55 => "*", 56 | 100 => "Alt", 57 => "Space", 58 => "Caps", 59 => "F1", 60 => "F2", 61 => "F3", 62 => "F4", 63 => "F5", 64 => "F6", 65 => "F7", 66 => "F8", 67 => "F9", 68 => "F10", 87 => "F11", 88 => "F12",
        71 => "7", 72 => "8", 73 => "9", 74 => "-", 75 => "4", 76 => "5", 77 => "6", 78 => "+", 79 => "1", 80 => "2", 81 => "3", 82 => "0", 83 => ".", 96 => "Enter", 98 => "/",
        102 => "Home", 103 => "↑", 104 => "PgUp", 105 => "←", 106 => "→", 107 => "End", 108 => "↓", 109 => "PgDn", 110 => "Ins", 111 => "Del", 125 | 126 => "Super", _ => return None,
    })
}
/// Turns presses into notes: a chord such as Ctrl+Z as one.
pub struct Hands { held: BTreeSet<u8>, last: u16 }
impl Default for Hands { fn default() -> Hands { Hands { held: BTreeSet::new(), last: 0 } } }
impl Hands {
    pub fn press(&mut self, name: &'static str, code: u16, down: bool) -> Option<Note> {
        const MODS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Super"];
        if let Some(i) = MODS.iter().position(|m| *m == name) { if down { self.held.insert(i as u8); } else { self.held.remove(&(i as u8)); } if !down && self.last == code { return None; } self.last = code; return None; }
        if !down { return None; }
        self.last = code;
        let mut s: String = self.held.iter().flat_map(|i| [MODS[*i as usize], "+"]).collect();
        s.push_str(name);
        Some(Note::Key(0, s))
    }
}
struct End(Arc<AtomicBool>);
impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); } }

pub fn watch(keys: bool, tell: impl Fn(Note) + Send + 'static) -> Option<Running> {
    let stop = Arc::new(AtomicBool::new(false));
    let end = End(stop.clone());
    let mut files: Vec<File> = devices().collect();
    if !files.is_empty() {
        std::thread::Builder::new().name("keys".into()).spawn(move || {
            let mut hands = Hands::default();
            let mut b = [0u8; 24 * 32];
            while !stop.load(Relaxed) {
                for f in &mut files { while let Ok(n) = f.read(&mut b) {
                    if n < 24 { break; }
                    for e in b[..n].chunks_exact(24) {
                        let (kind, code, v) = (u16::from_le_bytes([e[16], e[17]]), u16::from_le_bytes([e[18], e[19]]), i32::from_le_bytes([e[20], e[21], e[22], e[23]]));
                        if kind != 1 || v == 2 { continue; }
                        if (0x110..=0x112).contains(&code) { if v == 1 { tell(Note::Click(0, (code - 0x110) as u8, 0.0, 0.0)); } }
                        else if keys && let Some(k) = name(code) && let Some(x) = hands.press(k, code, v == 1) { tell(x); }
                    }
                } }
                std::thread::sleep(Duration::from_millis(8));
            }
        }).ok()?;
        return Some(Running(Box::new(end)));
    }
    // An X11 desktop, or the games on a Wayland desktop that still use X11.
    use x11rb::{connection::Connection, protocol::{Event, xinput::{ConnectionExt as _, Device, EventMask, XIEventMask}}};
    let (c, n) = x11rb::connect(None).ok()?;
    c.xinput_xi_query_version(2, 2).ok()?.reply().ok()?;
    let mask = XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE;
    c.xinput_xi_select_events(c.setup().roots[n].root, &[EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![mask] }]).ok()?.check().ok()?;
    std::thread::Builder::new().name("keys".into()).spawn(move || {
        let mut hands = Hands::default();
        while !stop.load(Relaxed) {
            match c.poll_for_event() {
                Ok(Some(Event::XinputRawButtonPress(e))) => if (1..=3).contains(&e.detail) { tell(Note::Click(0, [0, 2, 1][e.detail as usize - 1], 0.0, 0.0)); },
                Ok(Some(Event::XinputRawKeyPress(e))) => if keys && let Some(k) = name((e.detail as u16).saturating_sub(8)) && let Some(x) = hands.press(k, e.detail as u16, true) { tell(x); },
                Ok(Some(Event::XinputRawKeyRelease(e))) => if let Some(k) = name((e.detail as u16).saturating_sub(8)) { hands.press(k, e.detail as u16, false); },
                Ok(Some(_)) => {}
                Ok(None) => std::thread::sleep(Duration::from_millis(8)),
                Err(_) => return,
            }
        }
    }).ok()?;
    Some(Running(Box::new(end)))
}
