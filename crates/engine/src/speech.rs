//! Writes down what is said. The listening is done by whisper.cpp, a program of its own beside the app,
//! so nothing of it is in memory before it is asked for and none of its trouble can take a project down.
use crate::store;
use outtake_core::*;
use outtake_ff::Listener;
use std::{io::{BufRead, BufReader, Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, process::{Command, Stdio}};

/// What it needs to have learned. Fetched once, when subtitles are first wanted.
pub struct Model { pub id: &'static str, pub file: &'static str, pub bytes: u64, sum: &'static str, heads: &'static str }
pub const MODELS: [Model; 2] = [
    Model { id: "quick", file: "ggml-small-q5_1.bin", bytes: 190_085_487, sum: "6fe57ddcfdd1c6b07cdcc73aaf620810ce5fc771", heads: "small" },
    Model { id: "good", file: "ggml-large-v3-turbo-q5_0.bin", bytes: 574_041_195, sum: "e050f7970618a659205450ad97eb95a18d69c9ee", heads: "large.v3.turbo" },
];
const FROM: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";
impl Model {
    pub fn path(&self) -> PathBuf { store::data().join("speech").join(self.file) }
    pub fn here(&self) -> bool { std::fs::metadata(self.path()).is_ok_and(|m| m.len() > self.bytes / 2) }
    /// Where a browser gets it, for whoever has to carry it over by hand.
    pub fn link(&self) -> String { format!("{}{}", std::env::var("OUTTAKE_SPEECH_FROM").unwrap_or(FROM.into()), self.file) }
    /// Gets it, going on where the last try stopped.
    pub fn fetch(&self, tell: &dyn Fn(f32), stop: &dyn Fn() -> bool) -> Result<(), String> {
        let to = self.path();
        let part = to.with_extension("part");
        std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut have = std::fs::metadata(&part).map_or(0, |m| m.len());
        if store::room(to.parent().unwrap()).is_some_and(|r| r < self.bytes.saturating_sub(have) + 200_000_000) { return Err("There is not enough room on the disk".into()); }
        let (mut tries, mut last) = (0, have);
        loop {
            match self.pull(&part, &mut have, tell, stop) {
                Ok(()) => break,
                Err(_) if stop() => return Err(String::new()),
                Err(e) => { if have > last { last = have; tries = 0; } tries += 1; if tries > 4 { return Err(e); } std::thread::sleep(std::time::Duration::from_secs(tries)); }
            }
        }
        if sha1(&part, stop).map_err(|e| e.to_string())? != self.sum { let _ = std::fs::remove_file(&part); return Err("The download arrived damaged. Try again.".into()); }
        std::fs::rename(&part, &to).map_err(|e| e.to_string())
    }
    fn pull(&self, part: &Path, have: &mut u64, tell: &dyn Fn(f32), stop: &dyn Fn() -> bool) -> Result<(), String> {
        let lost = "The internet can't be reached";
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(std::time::Duration::from_secs(15))).build().into();
        let mut q = agent.get(self.link());
        if *have > 0 { q = q.header("Range", format!("bytes={have}-")); }
        let r = match q.call() {
            Ok(r) => r,
            // Everything was there already.
            Err(ureq::Error::StatusCode(416)) => return Ok(()),
            Err(ureq::Error::StatusCode(n)) => return Err(format!("{lost} ({n})")),
            Err(e) => return Err(format!("{lost} ({e})")),
        };
        let on = r.status() == 206;
        let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(part).map_err(|e| e.to_string())?;
        if !on { *have = 0; f.set_len(0).map_err(|e| e.to_string())?; }
        f.seek(SeekFrom::Start(*have)).map_err(|e| e.to_string())?;
        let mut body = r.into_body().into_reader();
        // Read beside this, so a line that died is noticed.
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<Vec<u8>, ()>>(16);
        std::thread::spawn(move || loop {
            let mut b = vec![0u8; 256 * 1024];
            match body.read(&mut b) { Ok(0) => break, Ok(n) => { b.truncate(n); if tx.send(Ok(b)).is_err() { break; } } Err(_) => { let _ = tx.send(Err(())); break; } }
        });
        let mut quiet = 0;
        loop {
            if stop() { return Err(String::new()); }
            match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(Ok(b)) => { quiet = 0; f.write_all(&b).map_err(|e| e.to_string())?; *have += b.len() as u64; tell(*have as f32 / self.bytes as f32); }
                Ok(Err(())) => return Err(lost.into()),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => { quiet += 1; if quiet > 150 { return Err(lost.into()); } }
                Err(_) => break,
            }
        }
        // A line that was cut looks like an end.
        if *have < self.bytes / 100 * 97 { return Err(lost.into()); }
        Ok(())
    }
}
/// Takes a file somebody fetched themselves.
pub fn adopt(from: &Path) -> Result<&'static Model, String> {
    let size = std::fs::metadata(from).map_err(|e| e.to_string())?.len();
    let name = from.file_name().unwrap_or_default().to_string_lossy().to_string();
    let m = MODELS.iter().find(|m| m.file == name || size.abs_diff(m.bytes) < 100_000).ok_or("This is not one of the files it can use")?;
    std::fs::create_dir_all(m.path().parent().unwrap()).and_then(|_| std::fs::copy(from, m.path())).map_err(|e| e.to_string())?;
    Ok(m)
}
fn sha1(path: &Path, stop: &dyn Fn() -> bool) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut add = |b: &[u8]| for c in b.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 { w[i] = u32::from_be_bytes(c[i * 4..i * 4 + 4].try_into().unwrap()); }
        for i in 16..80 { w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1); }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 { 0 => ((b & c) | (!b & d), 0x5A827999), 1 => (b ^ c ^ d, 0x6ED9EBA1), 2 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC), _ => (b ^ c ^ d, 0xCA62C1D6u32) };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) { *x = x.wrapping_add(y); }
    };
    let (mut buf, mut n, mut all) = (vec![0u8; 1 << 20], 0usize, 0u64);
    loop {
        if stop() { return Err(std::io::Error::other("")); }
        let r = f.read(&mut buf[n..])?;
        if r == 0 { break; }
        n += r; all += r as u64;
        let k = n / 64 * 64;
        add(&buf[..k]);
        buf.copy_within(k..n, 0);
        n -= k;
    }
    let mut last = buf[..n].to_vec();
    last.push(0x80);
    while last.len() % 64 != 56 { last.push(0); }
    last.extend((all * 8).to_be_bytes());
    add(&last);
    Ok(h.iter().map(|x| format!("{x:08x}")).collect())
}

/// The listening program, if it came with the app.
pub fn helper() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("OUTTAKE_HEAR") { return Some(p.into()); }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let name = if cfg!(windows) { "outtake-hear.exe" } else { "outtake-hear" };
    let near = [dir.join("hear"), dir.join("lib/hear"), dir.join("../lib/hear"), Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/hear").join(if cfg!(windows) { "windows" } else { "linux" })];
    near.into_iter().map(|d| d.join(name)).find(|p| p.exists())
}

/// A word and when it is said, in seconds of its file.
#[derive(Clone, PartialEq, Debug)]
pub struct Heard { pub s: String, pub from: f64, pub to: f64, /// Nothing is said for a while, or the sentence is over.
    pub end: bool }

/// Whisper likes these when there is nothing to hear.
const GHOSTS: [&str; 14] = ["ghiền mì gõ", "la la school", "subscribe cho kênh", "đăng ký kênh để", "không bỏ lỡ những video", "cảm ơn các bạn đã theo dõi", "hẹn gặp lại các bạn trong những video tiếp theo", "thanks for watching", "thank you for watching", "please subscribe", "like and subscribe", "subtitles by the amara", "subtitles by", "amara.org"];

/// Listens to some stretches of a file, in seconds. `lang` is vi, en or auto.
#[allow(clippy::too_many_arguments)]
pub fn hear(model: &Model, path: &Path, stream: usize, parts: &[(f64, f64)], lang: &str, tell: &dyn Fn(f32), stop: &dyn Fn() -> bool) -> Result<Vec<Heard>, String> {
    let helper = helper().ok_or("The part that listens is missing. Install the app again.")?;
    let dir = std::env::var_os("OUTTAKE_HEAR_WORK").filter(|_| std::env::var_os("OUTTAKE_MCP_LOCAL_ONLY").is_some()).map(PathBuf::from).unwrap_or_else(|| store::cache().join("hear"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let base = dir.join(format!("{}-{}", std::process::id(), store::now()));
    let wav = base.with_extension("wav");
    struct Gone(PathBuf);
    impl Drop for Gone { fn drop(&mut self) { for e in ["wav", "json"] { let _ = std::fs::remove_file(self.0.with_extension(e)); } } }
    let _gone = Gone(base.clone());
    let map = voice(path, stream, parts, &wav)?;
    if map.is_empty() { return Ok(vec![]); }
    tell(0.03);
    // On the graphics card first. A card that can't is no reason to give up.
    let mut r = run(&helper, model, &wav, &base, lang, true, tell, stop);
    if r.is_err() && !stop() { r = run(&helper, model, &wav, &base, lang, false, tell, stop); }
    if stop() { return Err(String::new()); }
    r?;
    let json = std::fs::read(base.with_extension("json")).map_err(|e| e.to_string())?;
    Ok(words(&json, &map))
}
fn run(helper: &Path, m: &Model, wav: &Path, out: &Path, lang: &str, card: bool, tell: &dyn Fn(f32), stop: &dyn Fn() -> bool) -> Result<(), String> {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut c = Command::new(helper);
    c.arg("-m").arg(m.path()).arg("-f").arg(wav).arg("-of").arg(out).args(["-l", lang, "-ojf", "-pp", "-sns", "-nfa", "-mc", "0", "-dtw", m.heads, "-t", &(if n > 4 { n / 2 } else { n }).clamp(1, 12).to_string()]);
    if !card { c.arg("-ng"); }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    // The app's own libraries must not get into it.
    c.env_remove("LD_LIBRARY_PATH");
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000 | 0x4000); }
    #[cfg(target_os="linux")] if std::env::var_os("OUTTAKE_MCP_LOCAL_ONLY").is_some(){
        use std::os::unix::process::CommandExt;
        let parent=std::process::id() as i32;
        // A helper must not outlive an abruptly killed native MCP worker.
        unsafe{c.pre_exec(move||{if libc::prctl(libc::PR_SET_PDEATHSIG,libc::SIGKILL)!=0||libc::getppid()!=parent {return Err(std::io::Error::other("Media worker ended"));}Ok(())});}
    }
    let mut p = c.spawn().map_err(|e| format!("The part that listens did not start: {e}"))?;
    #[cfg(unix)] unsafe { libc::setpriority(libc::PRIO_PROCESS, p.id(), 10); }
    let err = p.stderr.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || for l in BufReader::new(err).split(b'\n').map_while(Result::ok) { if tx.send(String::from_utf8_lossy(&l).trim().to_string()).is_err() { break; } });
    let mut last = std::collections::VecDeque::new();
    loop {
        if stop() { let _ = p.kill(); let _ = p.wait(); return Err(String::new()); }
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(l) => { if let Some(x) = l.split("progress =").nth(1).and_then(|x| x.trim().trim_end_matches('%').trim().parse::<f32>().ok()) { tell(0.05 + x / 100.0 * 0.95); } if !l.is_empty() { last.push_back(l); if last.len() > 3 { last.pop_front(); } } }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    let s = p.wait().map_err(|e| e.to_string())?;
    if s.success() && out.with_extension("json").exists() { Ok(()) } else { Err(format!("The part that listens stopped: {}", last.into_iter().collect::<Vec<_>>().join(" / "))) }
}
/// Writes the stretches one after the other as 16 kHz, with a breath between them. Gives back where in the file each began: (in the new file, in the old one, length).
fn voice(path: &Path, stream: usize, parts: &[(f64, f64)], to: &Path) -> Result<Vec<(f64, f64, f64)>, String> {
    const R: f64 = 48_000.0;
    let mut l = Listener::open(path, stream).map_err(|e| e.to_string())?;
    let mut low = [outtake_sound::effects::Biquad::default(), Default::default()];
    let mut out: Vec<u8> = vec![0; 44];
    let mut map = vec![];
    let mut b = vec![0f32; 4800 * 2];
    let (mut at, mut phase) = (0u64, 0usize);
    let mut parts: Vec<(u64, u64)> = parts.iter().map(|p| ((p.0.max(0.0) * R) as u64, (p.1 * R) as u64)).filter(|p| p.1 > p.0 + 2400).collect();
    parts.sort_unstable();
    let mut on = None;
    loop {
        let n = l.read(&mut b).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        for x in &mut low { x.low(7200.0, 0.7).run(&mut b[..n * 2]); }
        for f in b[..n * 2].chunks_exact(2) {
            let k = parts.partition_point(|p| p.1 <= at);
            let in_ = parts.get(k).filter(|p| p.0 <= at).map(|_| k);
            if in_ != on {
                if let Some(k) = in_ { if !map.is_empty() { out.extend(std::iter::repeat_n(0u8, 16_000)); } map.push(((out.len() - 44) as f64 / 32_000.0, at as f64 / R, (parts[k].1 - parts[k].0) as f64 / R)); phase = 0; }
                on = in_;
            }
            if on.is_some() { if phase == 0 { out.extend((((f[0] + f[1]) * 0.5).clamp(-1.0, 1.0) * 32767.0).round().to_bits_i16()); } phase = (phase + 1) % 3; }
            at += 1;
        }
        if parts.last().is_none_or(|p| at >= p.1) { break; }
    }
    // It wants more than a second.
    while out.len() < 44 + 36_000 { out.push(0); }
    let n = (out.len() - 44) as u32;
    let mut h = Vec::with_capacity(44);
    h.extend(b"RIFF"); h.extend((n + 36).to_le_bytes()); h.extend(b"WAVEfmt "); h.extend(16u32.to_le_bytes()); h.extend(1u16.to_le_bytes()); h.extend(1u16.to_le_bytes()); h.extend(16_000u32.to_le_bytes()); h.extend(32_000u32.to_le_bytes()); h.extend(2u16.to_le_bytes()); h.extend(16u16.to_le_bytes()); h.extend(b"data"); h.extend(n.to_le_bytes());
    out[..44].copy_from_slice(&h);
    std::fs::write(to, out).map_err(|e| e.to_string())?;
    Ok(map)
}
trait I16 { fn to_bits_i16(self) -> [u8; 2]; }
impl I16 for f32 { fn to_bits_i16(self) -> [u8; 2] { (self as i16).to_le_bytes() } }

#[derive(serde::Deserialize)] struct Out { #[serde(default)] transcription: Vec<Part> }
#[derive(serde::Deserialize)] struct Part { text: String, offsets: Span, #[serde(default)] tokens: Vec<Tok> }
#[derive(serde::Deserialize, Clone, Copy)] struct Span { from: i64, to: i64 }
#[derive(serde::Deserialize)] struct Tok { text: String, offsets: Option<Span>, #[serde(default = "none")] t_dtw: i64 }
fn none() -> i64 { -1 }
/// Reads what it wrote and puts the words back to where they stand in the file.
fn words(json: &[u8], map: &[(f64, f64, f64)]) -> Vec<Heard> {
    // Control signs in a string are a mistake to the reader.
    let clean: Vec<u8> = json.iter().map(|b| if *b < 32 && *b != b'\n' && *b != b'\t' { b' ' } else { *b }).collect();
    let Ok(o) = serde_json::from_str::<Out>(&String::from_utf8_lossy(&clean)) else { return vec![] };
    let back = |t: f64| { let i = map.partition_point(|m| m.0 <= t).saturating_sub(1); let m = map[i]; m.1 + (t - m.0).clamp(0.0, m.2) };
    let part_of = |t: f64| map.partition_point(|m| m.0 <= t).saturating_sub(1);
    let mut out: Vec<Heard> = vec![];
    let mut before = String::new();
    for p in &o.transcription {
        let low = p.text.trim().to_lowercase();
        if low.is_empty() || (low.starts_with(['[', '(', '♪', '*']) && low.ends_with([']', ')', '♪', '*'])) || GHOSTS.iter().any(|g| low.contains(g)) { continue; }
        // The same sentence over and over is its way of being lost.
        if low == before && low.split_whitespace().count() > 2 { continue; }
        before = low;
        let mut w: Vec<(String, f64, f64)> = vec![];
        for t in &p.tokens {
            if t.text.starts_with("[_") || t.text.starts_with("<|") { continue; }
            let s = t.offsets.unwrap_or(p.offsets);
            let (mut a, z) = (s.from as f64 / 1000.0, s.to as f64 / 1000.0);
            if t.t_dtw >= 0 { a = t.t_dtw as f64 / 100.0; }
            if t.text.starts_with(' ') || w.is_empty() { w.push((t.text.trim().into(), a, z)); } else { let l = w.last_mut().unwrap(); l.0.push_str(t.text.trim_end()); l.2 = z; }
        }
        w.retain(|x| x.0.chars().any(char::is_alphanumeric));
        if w.is_empty() {
            // No times for the words: they share the sentence's by their length.
            let all: usize = p.text.split_whitespace().map(|x| x.chars().count() + 1).sum();
            let (a, z, mut at) = (p.offsets.from as f64 / 1000.0, p.offsets.to as f64 / 1000.0, 0);
            for x in p.text.split_whitespace() { let n = x.chars().count() + 1; w.push((x.into(), a + (z - a) * at as f64 / all as f64, a + (z - a) * (at + n) as f64 / all as f64)); at += n; }
        }
        for i in 0..w.len() {
            // A word lasts until the next, unless there is a rest.
            let a = w[i].1.max(p.offsets.from as f64 / 1000.0 - 0.3);
            let next = w.get(i + 1).map_or(p.offsets.to as f64 / 1000.0, |n| n.1).max(a + 0.06);
            let z = next.min(a + 1.2);
            let (a, z) = if part_of(z) == part_of(a) { (back(a), back(z)) } else { let k = map[part_of(a)]; (back(a), k.1 + k.2) };
            let a = a.max(out.last().map_or(0.0, |l: &Heard| l.from + 0.02));
            let stop = w[i].0.ends_with(['.', '?', '!', '…']);
            if let Some(l) = out.last_mut() { if a - l.to > 0.7 { l.end = true; } if l.to > a { l.to = a; } }
            out.push(Heard { s: w[i].0.clone(), from: a, to: z.max(a + 0.05), end: stop });
        }
    }
    if let Some(l) = out.last_mut() { l.end = true; }
    out
}

/// Words on the timeline, gathered into lines. `most` is how many letters fit, `count` how many words at most (0 any).
pub fn lines(words: &[(String, T, T, bool)], most: usize, count: usize) -> Vec<Vec<Word>> {
    let mut out: Vec<Vec<Word>> = vec![];
    let (mut len, mut fresh) = (0, true);
    for (s, a, z, end) in words {
        let n = s.chars().count() + 1;
        if fresh || len + n > most + 1 || (count > 0 && out.last().is_some_and(|l| l.len() >= count)) { out.push(vec![]); len = 0; }
        out.last_mut().unwrap().push(Word { s: s.clone(), from: *a, to: *z });
        len += n;
        fresh = *end;
    }
    // One short word left alone goes to the line before, when it belongs there.
    if count == 0 { let mut i = 1; while i < out.len() { let near = out[i][0].from - out[i - 1].last().unwrap().to < SEC / 4; let n: usize = out[i - 1].iter().map(|w| w.s.chars().count() + 1).sum(); if out[i].len() == 1 && near && n + out[i][0].s.chars().count() < most + 7 { let mut x = out.remove(i); out[i - 1].append(&mut x); } else { i += 1; } } }
    out
}
pub const TRACK: &str = "Subtitles";
/// Puts the lines on a track of their own, in place of what stood there within the stretch.
pub fn lay(p: &mut Project, lines: Vec<Vec<Word>>, look: &Text, y: f32) -> Vec<Id> {
    let track = match p.pictures.iter().rfind(|t| t.name == TRACK) { Some(t) => t.id, None => { let id = p.id(); let mut t = Track::new(id); t.name = TRACK.into(); p.pictures.push(std::sync::Arc::new(t)); id } };
    let (from, to) = (lines.first().map_or(0, |l| l[0].from), lines.last().map_or(0, |l| l.last().unwrap().to));
    let old: Vec<Id> = p.track(track).map(|t| t.clips.iter().filter(|c| c.at < to && c.end() > from).map(|c| c.id).collect()).unwrap_or_default();
    p.take(&old);
    let starts: Vec<T> = lines.iter().map(|l| p.fps.snap(l[0].from)).collect();
    let mut out = vec![];
    for (i, l) in lines.into_iter().enumerate() {
        let at = starts[i];
        // It stays a moment, but never into the next.
        let mut end = p.fps.snap(l.last().unwrap().to + SEC / 4).max(at + p.fps.one() * 2);
        if let Some(n) = starts.get(i + 1) { if *n - end < SEC / 5 { end = *n; } }
        if end <= at { continue; }
        let mut t = look.clone();
        t.s = l.iter().map(|w| w.s.as_str()).collect::<Vec<_>>().join(" ");
        t.words = l.into_iter().map(|w| Word { from: w.from - at, to: w.to - at, ..w }).collect();
        let id = p.id();
        let mut c = Clip::new(id, What::Text(std::sync::Arc::new(t)), at, end - at);
        c.place.y = y.into();
        if p.lay(c, Some(track)) != track { continue; }
        out.push(id);
    }
    out
}
/// The subtitles as a file that YouTube and every player understand.
pub fn srt(p: &Project) -> String {
    let time = |t: T| { let m = us(t) / 1000; format!("{:02}:{:02}:{:02},{:03}", m / 3_600_000, m / 60_000 % 60, m / 1000 % 60, m % 1000) };
    let mut s = String::new();
    let Some(t) = p.pictures.iter().rfind(|t| t.name == TRACK) else { return s };
    for (i, c) in t.clips.iter().enumerate() { if let What::Text(x) = &c.what { s += &format!("{}\n{} --> {}\n{}\n\n", i + 1, time(c.at), time(c.end()), x.s.trim()); } }
    s
}
/// Reads such a file; the words of a line share its time.
pub fn read_srt(s: &str) -> Vec<Vec<Word>> {
    let time = |s: &str| -> Option<T> { let s = s.trim().split_whitespace().next()?.replace(',', "."); let mut t = 0.0; for x in s.split(':') { t = t * 60.0 + x.parse::<f64>().ok()?; } Some(from_secs(t)) };
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<Vec<Word>> = vec![];
    for b in s.trim_start_matches('\u{feff}').split("\n\n") {
        let l: Vec<&str> = b.trim().lines().collect();
        let Some(i) = l.iter().position(|x| x.contains("-->")) else { continue };
        let mut e = l[i].split("-->");
        let (Some(a), Some(z)) = (e.next().and_then(time), e.next().and_then(time)) else { continue };
        let mut text = String::new();
        let mut tag = false;
        for c in l[i + 1..].join(" ").chars() { match c { '<' => tag = true, '>' if tag => tag = false, _ if !tag => text.push(c), _ => {} } }
        let w: Vec<&str> = text.split_whitespace().collect();
        if w.is_empty() || z <= a { continue; }
        let all: usize = w.iter().map(|x| x.chars().count() + 1).sum();
        let mut at = 0;
        out.push(w.iter().map(|x| { let from = a + (z - a) * at as T / all as T; at += x.chars().count() + 1; Word { s: x.to_string(), from, to: a + (z - a) * at as T / all as T } }).collect());
    }
    out.sort_by_key(|l| l[0].from);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_sum_is_right() {
        let f = std::env::temp_dir().join(format!("outtake-sum-{}", std::process::id()));
        for (n, s) in [(0, "da39a3ee5e6b4b0d3255bfef95601890afd80709"), (1_000_000, "34aa973cd4c4daa4f61eeb2bdbad27316534016f")] { std::fs::write(&f, vec![b'a'; n]).unwrap(); assert_eq!(sha1(&f, &|| false).unwrap(), s); }
        let _ = std::fs::remove_file(f);
    }
    /// A line that breaks twice in the middle: it goes on where it stopped, and the file is whole.
    #[test]
    fn a_broken_line_is_picked_up_again() {
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        let dir = std::env::temp_dir().join(format!("outtake-get-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("whole"), &data).unwrap();
        let sum: &'static str = sha1(&dir.join("whole"), &|| false).unwrap().leak();
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        // Safety: no other test reads these.
        unsafe { std::env::set_var("OUTTAKE_SPEECH_FROM", format!("http://{}/", door.local_addr().unwrap())); std::env::set_var("OUTTAKE_DATA", &dir); }
        let d = data.clone();
        let asked = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let a2 = asked.clone();
        std::thread::spawn(move || for (n, c) in door.incoming().enumerate() {
            let mut c = c.unwrap();
            let mut q = String::new();
            let mut r = BufReader::new(c.try_clone().unwrap());
            loop { let mut l = String::new(); if r.read_line(&mut l).unwrap() < 3 { break; } q += &l.to_lowercase(); }
            let from: usize = q.split("bytes=").nth(1).and_then(|x| x.split('-').next()).and_then(|x| x.parse().ok()).unwrap_or(0);
            a2.lock().unwrap().push(from);
            let _ = write!(c, "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if from > 0 { "206 Partial Content" } else { "200 OK" }, d.len() - from);
            let end = if n < 2 { from + 1_000_000 } else { d.len() };
            let _ = c.write_all(&d[from..end]);
        });
        let m = Model { id: "t", file: "t.bin", bytes: data.len() as u64, sum, heads: "small" };
        m.fetch(&|_| {}, &|| false).unwrap();
        assert!(m.here());
        assert_eq!(std::fs::read(m.path()).unwrap(), data);
        let a = asked.lock().unwrap().clone();
        assert!(a.len() == 3 && a[0] == 0 && a[1] > 0 && a[2] > a[1], "{a:?}");
        // One that arrives wrong is thrown away.
        let bad = Model { id: "t", file: "u.bin", bytes: data.len() as u64, sum: "0", heads: "small" };
        assert!(bad.fetch(&|_| {}, &|| false).is_err() && !bad.here());
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn words_go_back_to_their_place() {
        let j = r#"{"transcription":[{"offsets":{"from":0,"to":1500},"text":" Chào các bạn.","tokens":[{"text":"[_BEG_]","t_dtw":-1},{"text":" Ch","offsets":{"from":0,"to":200},"t_dtw":10},{"text":"ào","offsets":{"from":200,"to":400},"t_dtw":20},{"text":" các","offsets":{"from":400,"to":600},"t_dtw":50},{"text":" bạn","offsets":{"from":600,"to":900},"t_dtw":70},{"text":".","offsets":{"from":900,"to":950},"t_dtw":90}]},
            {"offsets":{"from":2500,"to":3500},"text":" Hello there","tokens":[]},{"offsets":{"from":3500,"to":4500},"text":" Hãy subscribe cho kênh Ghiền Mì Gõ","tokens":[]}]}"#;
        // Two stretches: the first began at 10 s of the file, the second at 60 s.
        let w = words(j.as_bytes(), &[(0.0, 10.0, 2.0), (2.5, 60.0, 3.0)]);
        assert_eq!(w.iter().map(|w| w.s.as_str()).collect::<Vec<_>>(), ["Chào", "các", "bạn.", "Hello", "there"]);
        assert!((w[0].from - 10.1).abs() < 0.01 && (w[2].from - 10.7).abs() < 0.01 && (w[3].from - 60.0).abs() < 0.01, "{w:?}");
        assert!(w[2].end && !w[1].end && w[4].end);
        assert!(w.windows(2).all(|x| x[0].to <= x[1].from + 1e-9));
    }
    #[test]
    fn lines_break_where_they_should() {
        let w: Vec<(String, T, T, bool)> = "một hai ba bốn. năm sáu bảy tám chín mười".split(' ').enumerate().map(|(i, s)| (s.to_string(), i as T * SEC, (i as T + 1) * SEC, s.ends_with('.'))).collect();
        let l = lines(&w, 12, 0);
        assert!(l.iter().all(|l| l.iter().map(|w| w.s.chars().count() + 1).sum::<usize>() <= 20));
        assert_eq!(l.iter().map(|l| l.len()).sum::<usize>(), 10);
        assert!(l.iter().any(|l| l.last().unwrap().s == "bốn."));
        assert!(lines(&w, 99, 1).iter().all(|l| l.len() == 1));
    }
    #[test]
    fn a_subtitle_file_comes_back_the_same() {
        let l = read_srt("\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Xin chào</i>\r\nmọi người\r\n\r\n2\r\n00:01:00,000 --> 00:01:01,000\r\nHi\r\n");
        assert_eq!((l.len(), l[0].len(), l[0][0].from), (2, 4, SEC));
        let mut p = Project::new("", 1080, 1920, Fps::new(60));
        let ids = lay(&mut p, l, &Text::default(), 0.25);
        assert_eq!(ids.len(), 2);
        let s = srt(&p);
        assert!(s.contains("00:00:01,000 --> 00:00:02,") && s.contains("Xin chào mọi người"), "{s}");
        // Again in the same place: no second copy.
        let again = lay(&mut p, read_srt(&s), &Text::default(), 0.25);
        assert_eq!(p.clips().count(), again.len());
    }
}
