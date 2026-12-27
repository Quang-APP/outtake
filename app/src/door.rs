//! How one running copy talks to another: the editor to the recorder, and a shortcut to either. Only this computer can knock,
//! and only somebody who can read this person's files.
use outtake_engine::store;
use std::{io::{BufRead, BufReader, Write}, net::{Ipv4Addr, TcpListener, TcpStream}, path::PathBuf, time::Duration};

fn plate(name: &str) -> PathBuf { store::data().join(format!("{name}.door")) }
fn word() -> String {
    // Fresh every time, and nobody can guess it.
    use std::hash::{BuildHasher, Hasher};
    (0..2).map(|_| format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())).collect()
}
/// Opens a door under this name and hands over what is said at it. Goes away with the program.
pub fn open(name: &'static str, mut hear: impl FnMut(String) + Send + 'static) -> std::io::Result<()> {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let w = word();
    let f = plate(name);
    std::fs::create_dir_all(store::data())?;
    let _ = std::fs::remove_file(&f);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    write!(o.open(&f)?, "{} {w}", l.local_addr()?.port())?;
    std::thread::Builder::new().name("door".into()).spawn(move || for s in l.incoming().flatten() {
        let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
        let mut r = BufReader::new(std::io::Read::take(&s, 1 << 16));
        let (mut a, mut b) = (String::new(), String::new());
        if r.read_line(&mut a).is_ok() && a.trim_end() == w && r.read_line(&mut b).is_ok() { let _ = (&s).write_all(b"ok\n"); hear(b.trim_end().to_string()); }
    })?;
    Ok(())
}
/// Says something at a door. False when nobody is home.
pub fn knock(name: &str, what: &str) -> bool {
    let go = || -> Option<bool> {
        let s = std::fs::read_to_string(plate(name)).ok()?;
        let (port, w) = s.split_once(' ')?;
        let s = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port.parse::<u16>().ok()?).into(), Duration::from_millis(400)).ok()?;
        let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
        (&s).write_all(format!("{w}\n{}\n", what.replace('\n', " ")).as_bytes()).ok()?;
        let mut a = String::new();
        BufReader::new(&s).read_line(&mut a).ok()?;
        Some(a.starts_with("ok"))
    };
    go().unwrap_or(false)
}
