//! Brings the pictures of films and images onto the card in time. Every film that runs has a thread of its own that
//! reads ahead; when the timeline is pulled back and forth, only the newest wish counts.
use crate::{Eyes, Gpu, Pic, raster};
use outtake_core::{Clip, Id, Media, MediaKind, Project, SEC, T, Take, What, us};
use outtake_ff::{Frame, Reader, Want};
use std::{collections::{HashMap, HashSet, VecDeque}, path::{Path, PathBuf}, sync::{Arc, Condvar, Mutex}, time::{Duration, Instant}};

#[derive(Clone, Copy, Default, PartialEq)]
struct Ask { turn: u64, at: i64, /// Time in the file from one picture on the screen to the next; 0 while it stands still, less than nothing when it runs backwards.
    step: i64, ahead: usize, quit: bool }
#[derive(Default)]
struct Out { /// Where the film's first picture is, once one from before it was asked for: until then that one is seen.
    head: Option<i64>, frames: VecDeque<Frame>, /// The wish these belong to.
    turn: u64, ended: bool, broken: Option<String> }
struct Post { ask: Mutex<Ask>, bell: Condvar, out: Mutex<Out>, news: Condvar }
struct Lane { path: PathBuf, clip: Id, post: Arc<Post>, shown: Option<(i64, Arc<Pic>)>, spare: Option<Pic>, used: Instant, join:Option<std::thread::JoinHandle<()>> }
impl Drop for Lane { fn drop(&mut self) { {let mut a=self.post.ask.lock().unwrap();a.quit=true;a.turn+=1;} self.post.bell.notify_all();if let Some(j)=self.join.take(){let _=j.join();} } }
type Wake = Arc<dyn Fn() + Send + Sync>;

impl Lane {
    fn new(path: &Path, card: bool, exact:bool,wake: Wake) -> Lane {
        let post = Arc::new(Post { ask: Mutex::default(), bell: Condvar::new(), out: Mutex::default(), news: Condvar::new() });
        let (p, q) = (post.clone(), path.to_path_buf());
        let worker = std::thread::Builder::new().name("film".into()).spawn(move || run(&p, &q, card,exact,wake)).ok();
        Lane { path: path.into(), clip: 0, post, shown: None, spare: None, used: Instant::now(),join:if exact{worker}else{None} }
    }
    fn wish(&self, at: i64, step: i64, ahead: usize, jump: bool) -> u64 {
        let mut a = self.post.ask.lock().unwrap();
        if a.at == at && a.step == step && a.ahead == ahead && !jump { return a.turn; }
        // While it runs, a new time is no new wish: the thread is on its way there already.
        let runs = step != 0 && a.step.signum() == step.signum() && (a.step - step).abs() <= a.step.abs() / 4 && { let d = (at - a.at) * step.signum(); (0..=(step.abs() * 30).max(400_000)).contains(&d) };
        if !runs || jump { a.turn += 1; }
        (a.at, a.step, a.ahead) = (at, step, ahead);
        let t = a.turn;
        drop(a);
        self.post.bell.notify_all();
        t
    }
}
fn covers(o: &Out, at: i64, back: bool) -> Option<usize> {
    if back { return o.frames.iter().position(|f| f.t <= at); }
    let i = o.frames.partition_point(|f| f.t <= at);
    if i == 0 { return o.frames.front().filter(|f| Some(f.t) == o.head).map(|_| 0); }
    (i < o.frames.len() || o.ended || o.frames[i - 1].t + o.frames[i - 1].long > at).then(|| i - 1)
}
fn run(p: &Post, path: &Path, card: bool, exact:bool,wake: Wake) {
    let mut r = match Reader::open(path, Want { card,threads:2,..Default::default() }) { Ok(r) => if exact { r.strict() } else { r }, Err(e) => { let mut o = p.out.lock().unwrap(); o.broken = Some(e.0); o.ended = true; drop(o); p.news.notify_all(); wake(); return } };
    let mut done = Ask::default();
    loop {
        // What is wanted now?
        let a = {
            let mut a = p.ask.lock().unwrap();
            loop {
                if a.quit { return; }
                if a.turn != done.turn { break; }
                if a.step != 0 {
                    let mut o = p.out.lock().unwrap();
                    // Those that have been shown make room.
                    if a.step > 0 { while o.frames.len() > 1 && o.frames[1].t <= a.at { o.frames.pop_front(); } } else { while o.frames.len() > 1 && o.frames[0].t > a.at { o.frames.pop_front(); } }
                    if o.frames.len() < a.ahead && !o.ended { break; }
                }
                a = p.bell.wait(a).unwrap();
            }
            *a
        };
        let new = a.turn != done.turn;
        let put = |f: Result<Option<Frame>,outtake_ff::Error>, first: bool, ended: bool| { let mut o = p.out.lock().unwrap(); if first { o.frames.clear(); o.turn = a.turn; o.head = None; o.broken = None; } match f { Ok(Some(f)) => { if first && f.t > a.at { o.head = Some(f.t); } if o.frames.back().is_none_or(|l| l.t != f.t) { o.frames.push_back(f); } o.ended = ended; }, Ok(None) => { o.ended = true; }, Err(e) => { o.broken = Some(e.0); o.ended = true; } } drop(o); p.news.notify_all(); };
        let stale = || p.ask.lock().is_ok_and(|n| n.quit||n.turn != a.turn);
        if a.step == 0 {
            let f = r.at_or(a.at, stale);
            put(f, true, true);
            wake();
        } else if a.step > 0 {
            let far = a.step > r.step() * 5 / 2;
            if new { let f = r.at_or(a.at, stale); let e = !matches!(&f, Ok(Some(_))); put(f, true, e); wake(); }
            else if far {
                let last = p.out.lock().unwrap().frames.back().map_or(a.at, |f| f.t);
                let next = last.max(a.at - a.step) + a.step;
                let f = r.at(next);
                let e = f.as_ref().ok().and_then(|f| f.as_ref()).is_none_or(|f| f.t <= last);
                put(f, false, e);
            } else { let f = r.forward(); let e = !matches!(&f, Ok(Some(_))); put(f, false, e); }
        } else {
            // Backwards: a stretch is read forwards and handed out from its end.
            let to = if new { a.at } else { p.out.lock().unwrap().frames.back().map_or(a.at, |f| f.t - 1) };
            let n = (a.ahead as i64).max(1);
            let mut v: Vec<Frame> = vec![];
            let mut head = to < 0; let mut failed = None;
            for k in (0..n).rev() { let t = to - k * a.step.abs().max(r.step()); if t < 0 { continue; } match r.at_or(t, stale) { Ok(Some(f)) => { head |= f.t > t; if v.last().is_none_or(|l| l.t < f.t) { v.push(f); } }, Ok(None) => {}, Err(e) => { failed = Some(e.0); break; } } if stale() { break; } }
            let mut o = p.out.lock().unwrap();
            if !new && let Some(l) = o.frames.back() { v.retain(|f| f.t < l.t); }
            let e = v.is_empty() || head;
            if new { o.frames.clear(); o.turn = a.turn; o.head = None; o.broken = None; }
            if let Some(e) = failed { o.broken = Some(e); }
            o.frames.extend(v.into_iter().rev());
            o.ended = e || o.broken.is_some();
            drop(o);
            p.news.notify_all();
            wake();
        }
        done = a;
    }
}

pub struct Feed {
    g: Arc<Gpu>, wake: Wake, lanes: Vec<Lane>, images: HashMap<(Id, u32), Arc<Pic>>, image_used:HashSet<Id>, loading: Arc<Mutex<HashMap<(Id, u32), Option<raster::Image>>>>, cubes: HashMap<String, Option<Arc<wgpu::Texture>>>,cube_used:HashSet<String>,
    /// Smaller copies of heavy films, only for looking at.
    pub light: HashMap<Id, PathBuf>, pub takes: HashMap<Id, Arc<Take>>, /// Waits for the right picture instead of showing the nearest one.
    pub exact: bool, pub card: bool, busy: HashSet<Id>, /// Speed of the playhead; 0 while it stands.
    rate: f64, one: i64, now: T, jump: bool, pub late: u32, error: Option<String>,
}
impl Feed {
    pub fn new(g: Arc<Gpu>, wake: impl Fn() + Send + Sync + 'static) -> Feed { Feed { g, wake: Arc::new(wake), lanes: vec![], images: HashMap::new(), image_used:HashSet::new(), loading: Arc::default(), cubes: HashMap::new(),cube_used:HashSet::new(),light: HashMap::new(), takes: HashMap::new(), exact: false, card: true, busy: HashSet::new(), rate: 0.0, one: 16_667, now: 0, jump: false, late: 0, error: None } }
    pub fn take_error(&mut self) -> Option<String> { self.error.take() }
    /// Before a moment is painted. `rate` says how fast the playhead runs, `jump` that it was put elsewhere.
    pub fn ready(&mut self, p: &Project, t: T, rate: f64, jump: bool) {
        (self.rate, self.one, self.jump) = (rate, us(p.fps.one()), jump);
        self.now = t;
        self.busy.clear();
        if self.exact{self.images.retain(|k,_|self.image_used.contains(&k.0));self.image_used.clear();self.cubes.retain(|k,_|self.cube_used.contains(k));self.cube_used.clear();}
        let mut soon = vec![];
        // One short upcoming source window hides decoder startup on cuts without retaining old lanes.
        let ahead=if self.exact{SEC/5}else if rate>0.0{SEC*7/10}else{0};
        for tr in p.pictures.iter().filter(|x| p.plays(x)) {
            let i = tr.clips.partition_point(|c| c.at <= t);
            let half = |k: usize| tr.clips.get(k).and_then(|c| c.cut.as_ref()).map_or(0, |x| x.long / 2 + p.fps.one());
            if i > 0 && t < tr.clips[i - 1].end() { self.busy.insert(tr.clips[i - 1].id); if t < tr.clips[i - 1].at + half(i - 1) && i > 1 { self.busy.insert(tr.clips[i - 2].id); } }
            if i < tr.clips.len() {
                let c = &tr.clips[i];
                if c.at - t <= ahead + half(i) {
                    // Cut but not moved: the same thread simply reads on.
                    let on = i > 0 && { let b = &tr.clips[i - 1]; b.end() == c.at && b.what == c.what && !b.back && !c.back && (b.source(b.long) - c.source(0)).abs() < SEC / 20 && half(i) == 0 };
                    if !on { self.busy.insert(c.id); if matches!(c.what, What::Film { .. }) && t < c.at - half(i) { soon.push(c.clone()); } }
                }
            }
        }
        for c in soon { if self.exact && self.lanes.len()>=10 {break;} if let What::Film { media } = c.what && let Some(m) = p.media(media).cloned() { let first = c.source_us(-(c.cut.as_ref().map_or(0, |x| x.long / 2))).max(0); let n = self.lane(&c, &m, first); let step = self.step(&c, 0).max(1); let l = &mut self.lanes[n]; l.used = Instant::now(); l.wish(first,step,1,false); } }
        if self.exact {
            // Export waits for the exact frame, so keep only the active transition
            // lanes and at most one same-file decoder eligible for immediate reuse.
            // Real-time preview keeps its existing four-second look-behind cache.
            let needed:HashSet<PathBuf>=self.busy.iter().filter_map(|id|p.clip(*id)).filter_map(|c|if let What::Film{media}=c.what{p.media(media).map(|m|PathBuf::from(&m.path))}else{None}).collect();
            let mut kept:HashSet<PathBuf>=self.lanes.iter().filter(|l|self.busy.contains(&l.clip)).map(|l|l.path.clone()).collect();
            self.lanes.retain(|l|self.busy.contains(&l.clip)||(needed.contains(&l.path)&&kept.insert(l.path.clone())));
        }else{self.lanes.retain(|l|self.busy.contains(&l.clip)||l.used.elapsed()<Duration::from_secs(4));}
    }
    fn step(&self, c: &Clip, t: T) -> i64 { let s = (self.one as f64 * self.rate.abs().max(if self.exact { 1.0 } else { 0.0 }) * c.speed.at(t) as f64) as i64; if c.back != (self.rate < 0.0) { -s } else { s } }
    fn lane(&mut self, c: &Clip, m: &Media, at: i64) -> usize {
        let path = if self.exact { None } else { self.light.get(&m.id) }.cloned().unwrap_or_else(|| PathBuf::from(&m.path));
        if let Some(i) = self.lanes.iter().position(|l| l.clip == c.id && l.path == path) { return i; }
        // One that has nothing to do any more and knows this file; the nearest one.
        let free = self.lanes.iter().enumerate().filter(|(_, l)| l.path == path && !self.busy.contains(&l.clip)).min_by_key(|(_, l)| (l.post.ask.lock().unwrap().at - at).abs()).map(|x| x.0);
        if let Some(i) = free { self.lanes[i].clip = c.id; return i; }
        if self.lanes.len() >= 10 && let Some(i) = self.lanes.iter().enumerate().filter(|(_, l)| !self.busy.contains(&l.clip)).min_by_key(|(_, l)| l.used).map(|x| x.0) { self.lanes.swap_remove(i); }
        let mut l = Lane::new(&path,self.card,self.exact,self.wake.clone());
        l.clip = c.id;
        self.lanes.push(l);
        self.lanes.len() - 1
    }
    /// Whether everything that was asked for has arrived.
    pub fn settled(&self) -> bool { self.lanes.iter().filter(|l| self.busy.contains(&l.clip)).all(|l| { let a = *l.post.ask.lock().unwrap(); let o = l.post.out.lock().unwrap(); o.turn == a.turn && (a.step != 0 || o.ended) }) && self.loading.lock().unwrap().values().all(|v| v.is_some()) }
    pub fn forget(&mut self, media: Id) { self.images.retain(|k, _| k.0 != media); self.light.remove(&media); self.takes.remove(&media); self.lanes.clear(); // Discard even in-flight old image results.
        self.loading = Arc::default(); }
    pub fn lanes(&self) -> usize { self.lanes.len() }
}
/// Half as wide and half as high, every dot the mean of four.
fn half(i: raster::Image) -> raster::Image {
    if i.w < 2 || i.h < 2 { return i; }
    let (w, h, s) = ((i.w / 2) as usize, (i.h / 2) as usize, i.w as usize * 4);
    let mut data = vec![0u8; w * h * 4];
    for (y, o) in data.chunks_exact_mut(w * 4).enumerate() {
        let (a, b) = (&i.data[y * 2 * s..][..s], &i.data[(y * 2 + 1) * s..][..s]);
        for (x, o) in o.chunks_exact_mut(4).enumerate() { for c in 0..4 { let k = x * 8 + c; o[c] = ((a[k] as u32 + a[k + 4] as u32 + b[k] as u32 + b[k + 4] as u32 + 2) / 4) as u8; } }
    }
    raster::Image { w: w as u32, h: h as u32, data, shown: i.shown }
}
fn decoded(path: &Path) -> Option<raster::Image> {
    let f = Reader::open(path, Want { rgba: true, ..Default::default() }).ok()?.at(0).ok()??;
    let (w, h) = (f.w as u32, f.h as u32);
    let mut data = vec![0u8; (w * h * 4) as usize];
    let (d, s) = f.plane(0);
    for (o, i) in data.chunks_exact_mut(w as usize * 4).zip(d.chunks(s)) { for (o, p) in o.chunks_exact_mut(4).zip(i.chunks_exact(4)) { let a = p[3] as u32; o.copy_from_slice(&[(p[0] as u32 * a / 255) as u8, (p[1] as u32 * a / 255) as u8, (p[2] as u32 * a / 255) as u8, p[3]]); } }
    Some(raster::Image { w, h, data, shown: (w as f32, h as f32) })
}
impl Eyes for Feed {
    fn film(&mut self, c: &Clip, m: &Media, at: i64) -> Option<Arc<Pic>> {
        let n = self.lane(c, m, at);
        self.busy.insert(c.id);
        let v = self.step(c, self.now - c.at);
        let at = at.clamp(0, us(m.long).max(0));
        let (g, exact, jump) = (self.g.clone(), self.exact, self.jump);
        // Decoded frames may be RGBA or 10-bit. Budget lookahead by bytes, not only frame count.
        let bytes = u64::from(m.w.max(1)) * u64::from(m.h.max(1)) * 4;
        let per_lane = (192u64 << 20) / self.lanes.len().max(1) as u64;
        let ahead = (per_lane / bytes.max(1)).clamp(1, if exact { 2 } else { 7 }) as usize;
        let step = if exact || self.rate != 0.0 { v } else { 0 };
        let l = &mut self.lanes[n];
        l.used = Instant::now();
        let turn = l.wish(at, step, if step == 0 { 1 } else { ahead }, jump);
        let mut o = l.post.out.lock().unwrap();
        if exact { let end = Instant::now() + Duration::from_secs(20); while !(o.turn == turn && covers(&o, at, step < 0).is_some() || o.broken.is_some() || o.turn == turn && o.ended) { let (n, w) = l.post.news.wait_timeout(o, Duration::from_millis(500)).unwrap(); o = n; l.post.bell.notify_all(); if w.timed_out() && Instant::now() > end { break; } } }
        let chosen = if o.turn == turn { covers(&o, at, step < 0) } else { None };
        let missing_tail=chosen.is_some_and(|i| { let f=&o.frames[i]; o.ended && at>f.t.saturating_add(f.long.max(1)).saturating_add(f.long.max(100_000)) });
        if exact && (o.broken.is_some() || chosen.is_none() || missing_tail) {
            let reason = o.broken.as_deref().unwrap_or("Timed out or no exact frame available");
            self.error.get_or_insert_with(|| format!("Cannot render {} at {:.3}s: {reason}", m.path, at as f64 / 1e6));
            return None;
        }
        let i = chosen.or_else(|| if o.frames.is_empty() { None } else if step < 0 { Some(o.frames.len() - 1) } else { Some(o.frames.partition_point(|f| f.t <= at).saturating_sub(1)) });
        if step != 0 && covers(&o, at, step < 0).is_none() && !o.ended { self.late += 1; }
        let f = i.map(|i| o.frames[i].clone());
        drop(o);
        if step != 0 { l.post.bell.notify_all(); }
        if let Some(f) = f && l.shown.as_ref().is_none_or(|s| s.0 != f.t) {
            let old = l.shown.take().and_then(|s| Arc::try_unwrap(s.1).ok()).or(l.spare.take());
            l.shown = Some((f.t, Arc::new(Pic::load(&g, &f, old, (m.w as f32, m.h as f32), m.turn))));
        }
        let shown=l.shown.as_ref().map(|s| s.1.clone());
        // Beyond the warm-lane budget, exact export still renders every layer
        // but does not retain extra decoder threads between frames.
        if exact && self.lanes.len()>10 { self.lanes.swap_remove(n); }
        shown
    }
    fn image(&mut self, m: &Media, long: f32) -> Option<Arc<Pic>> {
        if self.exact{self.image_used.insert(m.id);}
        // Drawings are drawn as large as they are shown, in steps; photographs halved as often as it can't be seen.
        let size = if m.kind == MediaKind::Vector { ((long.clamp(16.0, 6000.0).log2() * 2.0).ceil() / 2.0).exp2() as u32 } else {
            let (side, most) = (m.w.max(m.h) as f32, self.g.device.limits().max_texture_dimension_2d.min(8192) as f32);
            let mut n = (side / long.max(16.0)).log2().floor().max(0.0) as u32;
            while side / (1u32 << n.min(31)) as f32 > most { n += 1; }
            1_000_000 + n
        };
        let k = (m.id, size);
        if let Some(p) = self.images.get(&k) { return Some(p.clone()); }
        let near = || self.images.iter().find(|x| x.0.0 == m.id).map(|x| x.1.clone());
        let load = { let (path, vector) = (PathBuf::from(&m.path), m.kind == MediaKind::Vector); move || if vector { std::fs::read(&path).ok().and_then(|d| raster::vector(&d, size as f32)) } else { let mut i = decoded(&path)?; for _ in 0..size - 1_000_000 { i = half(i); } Some(i) } };
        let mut l = self.loading.lock().unwrap();
        let got = match l.get(&k) {
            Some(Some(_)) => l.remove(&k).flatten(),
            Some(None) if !self.exact => return near(),
            _ if self.exact => { drop(l); load() }
            _ => { l.insert(k, None); let (q, w) = (self.loading.clone(), self.wake.clone()); drop(l); let near = near(); std::thread::spawn(move || { let i = load().unwrap_or(raster::Image { w: 1, h: 1, data: vec![0; 4], shown: (1.0, 1.0) }); q.lock().unwrap().insert(k, Some(i)); w(); }); return near; }
        };
        let Some(got) = got else { if self.exact { self.error.get_or_insert_with(|| format!("Cannot read image {}", m.path)); } return None };
        if got.w.max(got.h) > self.g.device.limits().max_texture_dimension_2d { if self.exact { self.error.get_or_insert_with(|| format!("Image exceeds GPU limit: {}", m.path)); } return None; }
        let p = Arc::new(Pic::image(&self.g, &got));
        self.images.retain(|x, _| x.0 != m.id);
        if self.images.values().map(|p| p.bytes()).sum::<usize>() > 384 << 20 { self.images.clear(); }
        self.images.insert(k, p.clone());
        Some(p)
    }
    fn cube(&mut self, path: &str) -> Option<Arc<wgpu::Texture>> {
        if self.exact{self.cube_used.insert(path.to_owned());}
        let g = self.g.clone();
        let cube = self.cubes.entry(path.into()).or_insert_with(|| {
            let (n, d) = lut(&std::fs::read_to_string(path).ok()?)?;
            let t = g.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: n }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D3, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
            g.queue.write_texture(t.as_image_copy(), &d, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 4), rows_per_image: Some(n) }, t.size());
            Some(Arc::new(t))
        }).clone();
        if self.exact && cube.is_none() { self.error.get_or_insert_with(|| format!("Cannot read LUT {path}")); }
        cube
    }
    fn keys(&mut self, m: &Media, us: i64) -> Vec<(String, f32)> { self.takes.get(&m.id).map_or(vec![], |t| t.pressed(us)) }
}
/// Reads a .cube file.
pub fn lut(s: &str) -> Option<(u32, Vec<u8>)> {
    let mut n = 0u32;
    let mut d = vec![];
    for l in s.lines() {
        let l = l.trim();
        if let Some(x) = l.strip_prefix("LUT_3D_SIZE") { n = x.trim().parse().ok()?; continue; }
        let mut w = l.split_whitespace();
        if let (Some(a), Some(b), Some(c)) = (w.next(), w.next(), w.next()) && let (Ok(a), Ok(b), Ok(c)) = (a.parse::<f32>(), b.parse::<f32>(), c.parse::<f32>()) { let q = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8; d.extend([q(a), q(b), q(c), 255]); }
    }
    ((2..=128).contains(&n) && d.len() == (n * n * n * 4) as usize).then_some((n, d))
}
