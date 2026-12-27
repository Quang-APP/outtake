//! Shortcuts that work while a game has the keyboard.
//! GNOME keeps them itself: they are entered among the person's own shortcuts, only when asked to, and call this program.
//! Windows and other X11 desktops let the running recorder listen.

pub const ALL: [(&str, &str); 4] = [("toggle", "Record and stop"), ("again", "Save the last moments"), ("mark", "Set a mark"), ("still", "Take a picture")];
/// How the keys are called, in the order of `ALL`.
pub fn keys() -> [&'static str; 4] { if cfg!(windows) { ["Ctrl+Shift+F9", "Ctrl+Shift+F10", "Ctrl+Shift+F8", "Ctrl+Shift+F7"] } else { ["Super+F9", "Super+F10", "Super+F8", "Super+F7"] } }

#[cfg(target_os = "linux")]
mod gnome {
    use super::*;
    use std::process::Command;
    const LIST: [&str; 2] = ["org.gnome.settings-daemon.plugins.media-keys", "custom-keybindings"];
    const HOME: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
    fn run(a: &[&str]) -> Option<String> { let o = Command::new("gsettings").args(a).output().ok()?; o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string()) }
    pub fn here() -> bool { std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| { let d = d.to_uppercase(); ["GNOME", "ZORIN", "UBUNTU", "UNITY", "POP"].iter().any(|n| d.contains(n)) }) && run(&["get", LIST[0], LIST[1]]).is_some() }
    fn list() -> Vec<String> { run(&["get", LIST[0], LIST[1]]).unwrap_or_default().split('\'').skip(1).step_by(2).map(String::from).collect() }
    fn path(a: &str) -> String { format!("{HOME}outtake-{a}/") }
    pub fn on() -> bool { let l = list(); ALL.iter().all(|a| l.contains(&path(a.0))) }
    pub fn set(on: bool) -> bool {
        // What somebody else entered there stays as it is.
        let mut l = list();
        l.retain(|p| !ALL.iter().any(|a| path(a.0) == *p));
        if on {
            let Ok(me) = std::env::current_exe() else { return false };
            // An AppImage or a wrapper knows itself by another name.
            let me = std::env::var("OUTTAKE_EXE").unwrap_or_else(|_| me.display().to_string());
            for (i, a) in ALL.iter().enumerate() {
                let s = format!("{}.custom-keybinding:{}", LIST[0], path(a.0));
                let key = keys()[i].replace("Super+", "<Super>");
                for (k, v) in [("name", format!("Outtake: {}", a.1)), ("command", format!("'{me}' signal {}", a.0)), ("binding", key)] { if run(&["set", &s, k, &v]).is_none() { return false; } }
                l.push(path(a.0));
            }
        }
        let v = if l.is_empty() { "@as []".to_string() } else { format!("[{}]", l.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", ")) };
        run(&["set", LIST[0], LIST[1], &v]).is_some()
    }
}
/// Whether the desktop itself keeps them, so that they also work while the recorder is closed.
pub fn kept() -> bool {
    #[cfg(target_os = "linux")]
    { gnome::here() }
    #[cfg(not(target_os = "linux"))]
    { false }
}
pub fn on() -> bool {
    #[cfg(target_os = "linux")]
    { gnome::on() }
    #[cfg(not(target_os = "linux"))]
    { false }
}
pub fn set(_on: bool) -> bool {
    #[cfg(target_os = "linux")]
    { gnome::set(_on) }
    #[cfg(not(target_os = "linux"))]
    { false }
}
/// Listens as long as what it gives back is kept. None where the desktop doesn't allow it.
pub fn listen(tell: impl Fn(&'static str) + Send + 'static) -> Option<outtake_record::Running> {
    #[cfg(target_os = "linux")]
    { if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_none() { None } else { outtake_record::linux::x11::hot(&[67, 68, 66, 65], move |i| tell(ALL[i].0)) } }
    #[cfg(windows)]
    { outtake_record::win::keys::hot(&[0x78, 0x79, 0x77, 0x76], move |i| tell(ALL[i].0)) }
    #[cfg(not(any(windows, target_os = "linux")))]
    { let _ = tell; None }
}
