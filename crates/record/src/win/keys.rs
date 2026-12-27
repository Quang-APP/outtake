//! Which keys and buttons are pressed, by asking for their state often. No hook, so nothing that a game's guard could take for a cheat.
use crate::Running;
use outtake_core::Note;
use std::{sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc}, time::Duration};
use windows::Win32::{Foundation::{LPARAM, WPARAM}, System::Threading::GetCurrentThreadId, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

struct End(Arc<AtomicBool>);
impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); } }
const MODS: [(u16, &str); 5] = [(0x11, "Ctrl"), (0x12, "Alt"), (0x10, "Shift"), (0x5B, "Super"), (0x5C, "Super")];
const KEYS: [(u16, &str); 48] = [(0x1B, "Esc"), (0x08, "Backspace"), (0x09, "Tab"), (0x0D, "Enter"), (0x20, "Space"), (0x14, "Caps"), (0x21, "PgUp"), (0x22, "PgDn"), (0x23, "End"), (0x24, "Home"), (0x25, "←"), (0x26, "↑"), (0x27, "→"), (0x28, "↓"), (0x2D, "Ins"), (0x2E, "Del"),
    (0x60, "0"), (0x61, "1"), (0x62, "2"), (0x63, "3"), (0x64, "4"), (0x65, "5"), (0x66, "6"), (0x67, "7"), (0x68, "8"), (0x69, "9"), (0x6A, "*"), (0x6B, "+"), (0x6D, "-"), (0x6E, "."), (0x6F, "/"),
    (0x70, "F1"), (0x71, "F2"), (0x72, "F3"), (0x73, "F4"), (0x74, "F5"), (0x75, "F6"), (0x76, "F7"), (0x77, "F8"), (0x78, "F9"), (0x79, "F10"), (0x7A, "F11"), (0x7B, "F12"), (0xBB, "="), (0xBC, ","), (0xBD, "-"), (0xBE, "."), (0xBF, "/")];
pub fn watch(keys: bool, _pointer: bool, tell: impl Fn(Note) + Send + 'static) -> Option<Running> {
    let stop = Arc::new(AtomicBool::new(false));
    let end = End(stop.clone());
    let all: Vec<(u16, String)> = KEYS.iter().map(|k| (k.0, k.1.to_string())).chain((0x30..=0x39).chain(0x41..=0x5A).map(|c| (c, (c as u8 as char).to_string()))).collect();
    std::thread::Builder::new().name("keys".into()).spawn(move || {
        let down = |k: u16| unsafe { GetAsyncKeyState(k as i32) as u16 & 0x8000 != 0 };
        let mut was = vec![false; all.len()];
        let mut click = [false; 3];
        while !stop.load(Relaxed) {
            for (i, k) in [1u16, 2, 4].into_iter().enumerate() { let d = down(k); if d && !click[i] { tell(Note::Click(0, i as u8, 0.0, 0.0)); } click[i] = d; }
            if keys { for (i, (k, n)) in all.iter().enumerate() {
                let d = down(*k);
                if d && !was[i] { let mut s: String = MODS.iter().filter(|m| down(m.0)).flat_map(|m| [m.1, "+"]).collect(); s.push_str(n); tell(Note::Key(0, s)); }
                was[i] = d;
            } }
            std::thread::sleep(Duration::from_millis(8));
        }
    }).ok()?;
    Some(Running(Box::new(end)))
}
/// Takes these keys together with Ctrl and Shift for ourselves, whoever has the keyboard. Tells which one was pressed.
pub fn hot(codes: &'static [u16], tell: impl Fn(usize) + Send + 'static) -> Option<Running> {
    struct Quit(u32);
    impl Drop for Quit { fn drop(&mut self) { unsafe { let _ = PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)); } } }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("shortcuts".into()).spawn(move || unsafe {
        let ok = codes.iter().enumerate().all(|(i, k)| RegisterHotKey(None, i as i32 + 1, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, *k as u32).is_ok());
        let _ = tx.send(ok.then(|| GetCurrentThreadId()));
        if !ok { return; }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { if m.message == WM_HOTKEY { tell(m.wParam.0 - 1); } }
        for i in 0..codes.len() { let _ = UnregisterHotKey(None, i as i32 + 1); }
    }).ok()?;
    Some(Running(Box::new(Quit(rx.recv().ok()??))))
}
