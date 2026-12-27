//! Asks the Wayland desktop for a screen or a window. The person picks it in the desktop's own window.
use crate::{linux::{dbus::{Bus, Value as V}, pw}, *};
use std::{io::Error, time::Duration};

const TO: &str = "org.freedesktop.portal.Desktop";
const AT: &str = "/org/freedesktop/portal/desktop";
const CAST: &str = "org.freedesktop.portal.ScreenCast";
struct Talk { bus: Bus, n: u32, face: &'static str }
impl Talk {
    /// Calls something that answers later, by a signal.
    fn ask(&mut self, what: &str, mut args: Vec<V>, mut options: Vec<(&'static str, V)>, patience: Duration) -> std::io::Result<V> {
        self.n += 1;
        options.push(("handle_token", V::text(format!("outtake{}_{}", std::process::id(), self.n))));
        args.push(V::table(options));
        let r = self.bus.call(TO, AT, self.face, what, &args)?;
        let handle = match r.first() { Some(V::Path(p)) => p.clone(), _ => return Err(Error::other("The desktop gave no answer")) };
        let until = Instant::now() + patience;
        loop {
            let Some(m) = self.bus.next(until.saturating_duration_since(Instant::now()))? else { return Err(Error::other("Nobody answered the desktop's question")) };
            if m.member != "Response" || m.path != handle { continue; }
            return match m.body.first() { Some(V::U32(0)) => Ok(m.body.get(1).cloned().unwrap_or(V::table([]))), Some(V::U32(1)) => Err(Error::other("no")), _ => Err(Error::other("The desktop turned it down")) };
        }
    }
}
/// One picture of all screens. The desktop writes it to a file and says where. The first time it may ask whether that is all right.
pub fn still() -> std::io::Result<String> {
    let mut bus = Bus::session()?;
    bus.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", &[V::text("type='signal',interface='org.freedesktop.portal.Request',member='Response'")])?;
    let mut t = Talk { bus, n: 0, face: "org.freedesktop.portal.Screenshot" };
    // Whoever once said no still gets the desktop's own way of choosing, which needs no leave.
    let r = match t.ask("Screenshot", vec![V::text("")], vec![("interactive", V::Bool(false)), ("modal", V::Bool(false))], Duration::from_secs(120)) { Ok(r) => r, Err(_) => t.ask("Screenshot", vec![V::text("")], vec![("interactive", V::Bool(true))], Duration::from_secs(600))? };
    r.get("uri").and_then(|v| v.inner().as_str()).map(String::from).ok_or_else(|| Error::other("The desktop gave no picture"))
}
fn number(v: Option<&V>) -> u32 { match v.map(V::inner) { Some(V::U32(n)) => *n, Some(V::I32(n)) => *n as u32, _ => 0 } }

/// Keeps the talk open: the desktop ends the recording when it closes.
pub fn start(token: Option<String>, p: Plan, sink: Arc<dyn Sink>) -> Result<Running, String> {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::Builder::new().name("portal".into()).spawn(move || {
        let s = sink.clone();
        let mut hold: Option<(Bus, String, Running)> = None;
        match open(token, p, sink) {
            Ok(x) => hold = Some(x),
            Err(e) => s.gone(if e.to_string() == "no" { "no".into() } else { e.to_string() }),
        }
        // Until the recorder lets go.
        let _ = rx.recv();
        if let Some((mut bus, session, run)) = hold { drop(run); let _ = bus.call(TO, &session, "org.freedesktop.portal.Session", "Close", &[]); }
    }).map_err(|e| e.to_string())?;
    Ok(Running(Box::new(tx)))
}
fn open(token: Option<String>, p: Plan, sink: Arc<dyn Sink>) -> std::io::Result<(Bus, String, Running)> {
    let mut bus = Bus::session()?;
    bus.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", &[V::text("type='signal',interface='org.freedesktop.portal.Request',member='Response'")])?;
    let mut get = |n: &str| bus.call(TO, AT, "org.freedesktop.DBus.Properties", "Get", &[V::text(CAST), V::text(n.to_string())]).ok().map_or(0, |r| number(r.first()));
    let (version, modes, kinds) = (get("version"), get("AvailableCursorModes"), get("AvailableSourceTypes"));
    if version == 0 { return Err(Error::other("This desktop has no way to record its screen (xdg-desktop-portal is missing)")); }
    let mut t = Talk { bus, n: 0, face: CAST };
    let short = Duration::from_secs(10);
    let r = t.ask("CreateSession", vec![], vec![("session_handle_token", V::text(format!("outtake{}", std::process::id())))], short)?;
    let session = match r.get("session_handle").map(V::inner) { Some(V::Str(s) | V::Path(s)) => s.clone(), _ => return Err(Error::other("The desktop gave no session")) };
    // With its place told apart (4) the pointer can be followed later; else painted in (2) or left out (1).
    let mode = if modes & 4 != 0 { 4 } else if p.pointer && modes & 2 != 0 { 2 } else { 1 };
    let mut o = vec![("types", V::U32(if kinds & 3 == 0 { 1 } else { kinds & 3 })), ("multiple", V::Bool(false))];
    if modes != 0 { o.push(("cursor_mode", V::U32(mode))); }
    if version >= 4 { o.push(("persist_mode", V::U32(2))); if let Some(t) = token { o.push(("restore_token", V::text(t))); } }
    t.ask("SelectSources", vec![V::Path(session.clone())], o, short)?;
    let r = t.ask("Start", vec![V::Path(session.clone()), V::text("")], vec![], Duration::from_secs(3600))?;
    if let Some(k) = r.get("restore_token").and_then(|v| v.inner().as_str()) { sink.token(k.into()); }
    let node = match r.get("streams").map(V::inner).and_then(|s| s.items().first().cloned()) { Some(V::Struct(v)) => number(v.first()), _ => 0 };
    if node == 0 { return Err(Error::other("The desktop gave no picture")); }
    t.bus.files.clear();
    t.bus.call(TO, AT, CAST, "OpenPipeWireRemote", &[V::Path(session.clone()), V::table([])])?;
    let fd = t.bus.files.pop_back().ok_or_else(|| Error::other("The desktop didn't open the door to PipeWire"))?;
    let run = pw::start(Some(fd), node, p, sink).map_err(Error::other)?;
    Ok((t.bus, session, run))
}
