//! PulseAudio, and PipeWire which speaks the same language. A connection of its own for every stream, read on a thread of its own.

use super::{Device, Gone, Hear, Play, Running, Slide, Steps, Whose, talks};
use pulseaudio::protocol::{self as p, Command};
use std::collections::{HashMap, VecDeque};
use std::ffi::CString;
use std::io::{BufReader, Read};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::Relaxed}};
use std::time::Duration;

type Sock = BufReader<UnixStream>;
struct Stop { sock: UnixStream, quiet: Arc<AtomicBool> }
impl Drop for Stop { fn drop(&mut self) { self.quiet.store(true, Relaxed); let _ = self.sock.shutdown(std::net::Shutdown::Both); } }

pub fn here() -> bool { pulseaudio::socket_path_from_env().is_some_and(|p| UnixStream::connect(p).is_ok()) }
fn say(e: impl std::fmt::Display) -> String { e.to_string() }
fn open() -> Result<(Sock, u16, u32), String> {
    let at = pulseaudio::socket_path_from_env().ok_or("no sound server")?;
    let s = UnixStream::connect(at).map_err(say)?;
    s.set_read_timeout(Some(Duration::from_secs(5))).map_err(say)?;
    let mut s = BufReader::with_capacity(16 << 10, s);
    let cookie = pulseaudio::cookie_path_from_env().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    let a: p::AuthReply = ask(&mut s, p::MAX_VERSION, Command::Auth(p::AuthParams { version: p::MAX_VERSION, supports_shm: false, supports_memfd: false, cookie }))?;
    let v = p::MAX_VERSION.min(a.version);
    let mut props = p::Props::new();
    props.set(p::Prop::ApplicationName, c"Outtake".to_owned());
    props.set(p::Prop::ApplicationIconName, c"outtake".to_owned());
    let c: p::SetClientNameReply = ask(&mut s, v, Command::SetClientName(props))?;
    Ok((s, v, c.client_id))
}
fn ask<R: p::CommandReply>(s: &mut Sock, v: u16, c: Command) -> Result<R, String> {
    p::write_command_message(s.get_mut(), 1, &c, v).map_err(say)?;
    p::read_reply_message::<R>(s, v).map(|r| r.1).map_err(say)
}
fn text(s: &Option<CString>, or: &CString) -> String { s.as_ref().unwrap_or(or).to_string_lossy().into_owned() }
pub fn list(mic: bool) -> Result<Vec<Device>, String> {
    let (mut s, v, _) = open()?;
    Ok(if mic {
        let l: p::SourceInfoList = ask(&mut s, v, Command::GetSourceInfoList)?;
        // What a loudspeaker plays can be recorded too, but nobody speaks into it.
        l.into_iter().filter(|x| x.sink_name_or_none().is_none()).map(|x| Device { name: text(&x.description, &x.name), id: x.name.to_string_lossy().into_owned() }).collect()
    } else {
        let l: p::SinkInfoList = ask(&mut s, v, Command::GetSinkInfoList)?;
        l.into_iter().map(|x| Device { name: text(&x.description, &x.name), id: x.name.to_string_lossy().into_owned() }).collect()
    })
}
trait Loop { fn sink_name_or_none(&self) -> Option<&CString>; }
impl Loop for p::SourceInfo { fn sink_name_or_none(&self) -> Option<&CString> { self.monitor_of_sink_name.as_ref() } }

fn spec(ch: usize) -> (p::SampleSpec, p::ChannelMap) { (p::SampleSpec { format: p::SampleFormat::Float32Le, channels: ch as u8, sample_rate: 48_000 }, if ch == 1 { p::ChannelMap::mono() } else { p::ChannelMap::stereo() }) }
fn floats(b: &[u8]) -> impl Iterator<Item = f32> + '_ { b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())) }

pub fn record(id: &str, input: Option<u32>, ch: usize, mut f: Hear, gone: Gone) -> Result<Running, String> {
    let (mut s, v, _) = open()?;
    let (sample_spec, channel_map) = spec(ch);
    let step = 480 * ch * 4;
    let mut props = p::Props::new();
    props.set(p::Prop::MediaName, c"Outtake".to_owned());
    let r: p::CreateRecordStreamReply = ask(&mut s, v, Command::CreateRecordStream(p::RecordStreamParams {
        sample_spec, channel_map, source_index: None, source_name: (id.is_empty() && input.is_none()).then(|| p::DEFAULT_SOURCE.to_owned()).or_else(|| CString::new(id).ok().filter(|i| !i.is_empty())),
        buffer_attr: p::stream::BufferAttr { max_length: u32::MAX, fragment_size: step as u32, ..Default::default() }, flags: p::stream::StreamFlags { adjust_latency: true, ..Default::default() },
        direct_on_input_index: input, cvolume: Some(p::ChannelVolume::norm(ch as u8 as _)), props, ..Default::default()
    }))?;
    let quiet = Arc::new(AtomicBool::new(false));
    let stop = Stop { sock: s.get_ref().try_clone().map_err(say)?, quiet: quiet.clone() };
    let _ = s.get_ref().set_read_timeout(None);
    std::thread::Builder::new().name("sound-mic".into()).spawn(move || {
        let mut steps = Steps::new(480 * ch);
        let mut b = vec![];
        let end = loop {
            let d = match p::read_descriptor(&mut s) { Ok(d) => d, Err(e) => break say(e) };
            if d.channel == u32::MAX {
                match Command::read_tag_prefixed(&mut s, v) { Ok((_, Command::RecordStreamKilled(_))) => break "the microphone is gone".into(), Err(e) => break say(e), _ => {} }
            } else {
                b.resize(d.length as usize, 0);
                if let Err(e) = s.read_exact(&mut b) { break say(e); }
                if d.channel == r.channel { steps.add(floats(&b), &mut *f); }
            }
        };
        if !quiet.load(Relaxed) { gone(end); }
    }).map_err(say)?;
    Ok(Running(Box::new(stop)))
}
pub fn play(id: &str, mut f: Play, gone: Gone) -> Result<Running, String> {
    let (mut s, v, _) = open()?;
    let (sample_spec, channel_map) = spec(2);
    let step = 480 * 2 * 4u32;
    let mut props = p::Props::new();
    props.set(p::Prop::MediaName, c"Outtake".to_owned());
    // No role is given. With "phone", many systems silence the music of others or turn it down.
    let r: p::CreatePlaybackStreamReply = ask(&mut s, v, Command::CreatePlaybackStream(p::PlaybackStreamParams {
        sample_spec, channel_map, sink_name: Some(if id.is_empty() { p::DEFAULT_SINK.to_owned() } else { CString::new(id).map_err(say)? }),
        buffer_attr: p::stream::BufferAttr { max_length: step * 8, target_length: step * 3, pre_buffering: step, minimum_request_length: step, ..Default::default() }, flags: p::stream::StreamFlags { adjust_latency: true, ..Default::default() },
        cvolume: Some(p::ChannelVolume::norm(2)), props, ..Default::default()
    }))?;
    let quiet = Arc::new(AtomicBool::new(false));
    let stop = Stop { sock: s.get_ref().try_clone().map_err(say)?, quiet: quiet.clone() };
    let _ = s.get_ref().set_read_timeout(None);
    std::thread::Builder::new().name("sound-ear".into()).spawn(move || {
        let mut left: VecDeque<u8> = VecDeque::new();
        let mut buf = vec![0f32; 960];
        let mut fill = |s: &mut Sock, n: usize| -> Result<(), String> {
            while left.len() < n { f(&mut buf); left.extend(buf.iter().flat_map(|x| x.to_le_bytes())); }
            let b: Vec<u8> = left.drain(..n).collect();
            p::write_memblock(s.get_mut(), r.channel, &b, 0).map_err(say)
        };
        let mut run = || -> Result<(), String> {
            fill(&mut s, r.requested_bytes as usize)?;
            loop {
                match p::read_command_message(&mut s, v).map_err(say)?.1 {
                    Command::Request(q) if q.channel == r.channel => fill(&mut s, q.length as usize)?,
                    Command::PlaybackStreamKilled(_) => return Err("the loudspeaker is gone".into()),
                    _ => {}
                }
            }
        };
        let end = run().err().unwrap_or_default();
        if !quiet.load(Relaxed) { gone(end); }
    }).map_err(say)?;
    Ok(Running(Box::new(stop)))
}

/// Whether a process is this one, or was started by it, however far down.
fn comes_from(mut n: u32, from: u32) -> bool {
    for _ in 0..32 {
        if n == from { return true; }
        // The name in the middle may hold spaces and brackets, so it is read from behind it.
        let Some(up) = std::fs::read_to_string(format!("/proc/{n}/stat")).ok().and_then(|s| s.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()) else { return false };
        if up <= 1 { return false; }
        n = up;
    }
    false
}
fn same(a: &str, b: &str) -> bool {
    let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let (a, b) = (bare(a), bare(b));
    a.len() > 2 && b.len() > 2 && (a == b || a.starts_with(&b) || b.starts_with(&a))
}

/// The sound server lets every program be heard alone. So all are gathered but this one, and the talk doesn't go round in circles.
pub fn overhear(who: Whose, mut f: Hear) -> Result<Running, String> {
    struct End(Arc<AtomicBool>);
    impl Drop for End { fn drop(&mut self) { self.0.store(true, Relaxed); } }
    let (mut s, v, _) = open()?;
    let stop = Arc::new(AtomicBool::new(false));
    let end = End(stop.clone());
    std::thread::Builder::new().name("sound-tv".into()).spawn(move || {
        let pid = std::process::id();
        let mut on: HashMap<u32, (Running, Arc<Mutex<Slide>>)> = HashMap::new();
        let begun = std::time::Instant::now();
        let mut n = 0u64;
        while !stop.load(Relaxed) {
            if n % 100 == 0 {
                let l = ask::<p::ClientInfoList>(&mut s, v, Command::GetClientInfoList).unwrap_or_default();
                let word = |c: &p::ClientInfo, k| c.props.get(k).map(|x| String::from_utf8_lossy(x).trim_end_matches('\0').to_string());
                let number = |c: &p::ClientInfo| word(c, p::Prop::ApplicationProcessId).and_then(|x| x.parse::<u32>().ok());
                let own = |c: &p::ClientInfo| number(c) == Some(pid) || c.name.to_bytes() == b"Outtake";
                let names = [p::Prop::ApplicationName, p::Prop::ApplicationProcessBinary];
                let chats = |c: &p::ClientInfo| names.into_iter().any(|k| word(c, k).is_some_and(|w| talks(&w)));
                let ok: Vec<u32> = match &who {
                    Whose::All => l.iter().filter(|c| !own(c)).map(|c| c.index).collect(),
                    Whose::Talk => l.iter().filter(|c| !own(c) && chats(c)).map(|c| c.index).collect(),
                    Whose::Rest => l.iter().filter(|c| !own(c) && !chats(c)).map(|c| c.index).collect(),
                    Whose::Only(o) => {
                        // A browser plays through a process that it started. In a sandbox the numbers differ, and only the name is left.
                        let tree: Vec<u32> = l.iter().filter(|c| !own(c) && number(c).is_some_and(|n| comes_from(n, o.pid))).map(|c| c.index).collect();
                        if tree.is_empty() { l.iter().filter(|c| !own(c) && [p::Prop::ApplicationName, p::Prop::ApplicationProcessBinary].into_iter().any(|k| word(c, k).is_some_and(|w| same(&w, &o.name)))).map(|c| c.index).collect() } else { tree }
                    }
                };
                let Ok(l) = ask::<p::SinkInputInfoList>(&mut s, v, Command::GetSinkInputInfoList) else { return };
                let now: Vec<(u32, u32)> = l.into_iter().filter(|i| i.client_index.map_or(matches!(who, Whose::All | Whose::Rest), |c| ok.contains(&c))).map(|i| (i.index, i.sink_index)).collect();
                on.retain(|i, _| now.iter().any(|x| x.0 == *i));
                for (i, sink) in now {
                    if on.contains_key(&i) { continue; }
                    let Ok(sinks) = ask::<p::SinkInfoList>(&mut s, v, Command::GetSinkInfoList) else { return };
                    let Some(from) = sinks.into_iter().find(|x| x.index == sink).and_then(|x| x.monitor_source_name) else { continue };
                    let q = Arc::new(Mutex::new(Slide::new(960)));
                    let q2 = q.clone();
                    if let Ok(r) = record(&from.to_string_lossy(), Some(i), 2, Box::new(move |b| q2.lock().unwrap().push(b)), Box::new(|_| {})) { on.insert(i, (r, q)); }
                }
            }
            let mut b = [0f32; 960];
            let mut one = [0f32; 960];
            for (_, q) in on.values() {
                q.lock().unwrap().pull(&mut one);
                for (b, x) in b.iter_mut().zip(&one) { *b += x; }
            }
            for x in &mut b { *x = x.clamp(-1.0, 1.0); }
            f(&b);
            n += 1;
            std::thread::sleep((begun + Duration::from_millis(n * 10)).saturating_duration_since(std::time::Instant::now()));
        }
    }).map_err(say)?;
    Ok(Running(Box::new(end)))
}
