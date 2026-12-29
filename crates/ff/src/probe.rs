use crate::*;
use std::ffi::c_int;

#[derive(Clone, Debug, PartialEq)]
pub struct Picture { pub stream: usize, /// As it is shown: after turning it and stretching its pixels.
    pub w: usize, pub h: usize, pub turn: i32, pub fps: (i32, i32), pub long: i64, pub codec: String, pub alpha: bool, pub deep: bool, pub still: bool, /// The time between two pictures that can be shown without the ones before.
    pub gop: i64 }
#[derive(Clone, Debug, PartialEq)]
pub struct Track { pub stream: usize, pub rate: i32, pub channels: i32, pub name: String, pub codec: String, pub long: i64 }
#[derive(Clone, Debug, PartialEq)]
pub struct Probe { pub long: i64, pub picture: Option<Picture>, pub sound: Vec<Track>, pub format: String }

pub(crate) struct Input(pub *mut sys::AVFormatContext);
unsafe impl Send for Input {}
impl Input {
    pub fn open(p: &Path) -> Result<Input> {
        unsafe {
            let n = name(p)?;
            let mut c = std::ptr::null_mut();
            // A headless MCP decode may only open self-contained local media, not playlists,
            // network protocols or a sequence of other files. The GUI is unchanged.
            let mut options = std::ptr::null_mut();
            if std::env::var_os("OUTTAKE_MCP_LOCAL_ONLY").is_some() {
                for (key, value) in [
                    ("protocol_whitelist", "file"),
                    ("format_whitelist", "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpegts,flv,asf,mpeg,mp3,wav,flac,ogg,aac,opus,gif,apng,png_pipe,jpeg_pipe,webp_pipe,bmp_pipe,tiff_pipe,targa_pipe"),
                ] {
                    sys::av_dict_set(&mut options, crate::c(key).as_ptr(), crate::c(value).as_ptr(), 0);
                }
            }
            let result = sys::avformat_open_input(&mut c, n.as_ptr(), std::ptr::null(), &mut options);
            sys::av_dict_free(&mut options);
            ok(result)?;
            let i = Input(c);
            (*c).flags |= sys::AVFMT_FLAG_GENPTS as c_int;
            ok(sys::avformat_find_stream_info(c, std::ptr::null_mut()))?;
            Ok(i)
        }
    }
    pub fn streams(&self) -> &[*mut sys::AVStream] { unsafe { std::slice::from_raw_parts((*self.0).streams, (*self.0).nb_streams as usize) } }
    pub fn start(&self) -> i64 { let s = unsafe { (*self.0).start_time }; if s == NONE { 0 } else { s } }
}
impl Drop for Input { fn drop(&mut self) { unsafe { sys::avformat_close_input(&mut self.0) } } }

fn text(p: *const std::ffi::c_char) -> String { if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() } } }
pub(crate) fn turned(s: &sys::AVStream) -> i32 {
    unsafe {
        let p = &*s.codecpar;
        let d = sys::av_packet_side_data_get(p.coded_side_data, p.nb_coded_side_data, sys::AV_PKT_DATA_DISPLAYMATRIX);
        if d.is_null() || (*d).size < 36 { return 0; }
        let a = -sys::av_display_rotation_get((*d).data as *const i32);
        if a.is_nan() { 0 } else { ((a / 90.0).round() as i32).rem_euclid(4) * 90 }
    }
}
fn us(t: i64, b: sys::AVRational) -> i64 { if t == NONE { 0 } else { unsafe { sys::av_rescale_q(t, b, US) } } }

/// Looks at a file without reading it through.
pub fn probe(p: &Path) -> Result<Probe> {
    let i = Input::open(p)?;
    unsafe {
        let f = &*i.0;
        let format = text((*f.iformat).name);
        let still = format.ends_with("_pipe") || format == "image2" || format == "ico";
        let mut long = if f.duration == NONE { 0 } else { f.duration };
        let mut picture: Option<Picture> = None;
        let mut sound = vec![];
        for (n, s) in i.streams().iter().enumerate() {
            let s = &**s;
            let c = &*s.codecpar;
            let slong = us(s.duration, s.time_base);
            let codec = text(sys::avcodec_get_name(c.codec_id));
            if c.codec_type == sys::AVMEDIA_TYPE_VIDEO {
                // A cover of a music file is not a film.
                if s.disposition & sys::AV_DISPOSITION_ATTACHED_PIC as c_int != 0 || picture.is_some() || c.width <= 0 { continue; }
                let turn = turned(s);
                let mut r = sys::av_guess_frame_rate(i.0, s as *const _ as *mut _, std::ptr::null_mut());
                if r.num <= 0 || r.den <= 0 || r.num as f64 / r.den as f64 > 480.0 { r = s.avg_frame_rate; }
                if r.num <= 0 || r.den <= 0 { r = sys::AVRational { num: 30, den: 1 }; }
                let sar = sys::av_guess_sample_aspect_ratio(i.0, s as *const _ as *mut _, std::ptr::null_mut());
                let (mut w, mut h) = (c.width as usize, c.height as usize);
                if sar.num > 0 && sar.den > 0 && sar.num != sar.den { w = (w as f64 * sar.num as f64 / sar.den as f64).round() as usize; }
                if turn % 180 != 0 { std::mem::swap(&mut w, &mut h); }
                let d = sys::av_pix_fmt_desc_get(c.format as _);
                let alpha = !d.is_null() && (*d).flags & sys::AV_PIX_FMT_FLAG_ALPHA as u64 != 0 || c.format == sys::AV_PIX_FMT_PAL8 as i32
                    || !sys::av_dict_get(s.metadata, c"alpha_mode".as_ptr(), std::ptr::null(), 0).is_null();
                let deep = !d.is_null() && (*d).comp[0].depth > 8;
                let mut count = sys::avformat_index_get_entries_count(s);
                // Matroska reads its index at the first jump.
                if count < 2 && format.starts_with("matroska") && long > 0 { sys::av_seek_frame(i.0, n as i32, sys::av_rescale_q(long / 2, US, s.time_base), sys::AVSEEK_FLAG_BACKWARD as c_int); count = sys::avformat_index_get_entries_count(s); }
                let (mut keys, mut first, mut last) = (0i64, NONE, 0);
                for k in 0..count.min(5000) { let e = &*sys::avformat_index_get_entry(s as *const _ as *mut _, k); if e.flags() & 1 != 0 { keys += 1; if first == NONE { first = e.timestamp; } last = e.timestamp; } }
                let gop = if keys > 1 { us(last - first, s.time_base) / (keys - 1) } else { 0 };
                picture = Some(Picture { stream: n, w, h, turn, fps: (r.num, r.den), long: slong, codec, alpha, deep, still: still || (long == 0 && s.nb_frames <= 1 && format != "matroska,webm"), gop });
                long = long.max(slong);
            } else if c.codec_type == sys::AVMEDIA_TYPE_AUDIO && c.sample_rate > 0 {
                let t = sys::av_dict_get(s.metadata, c"title".as_ptr(), std::ptr::null(), 0);
                sound.push(Track { stream: n, rate: c.sample_rate, channels: c.ch_layout.nb_channels, name: if t.is_null() { String::new() } else { text((*t).value) }, codec, long: slong });
                long = long.max(slong);
            }
        }
        if let Some(p) = &mut picture && p.long <= 0 { p.long = long; }
        if picture.is_none() && sound.is_empty() { return err("there is no picture and no sound in this file"); }
        Ok(Probe { long, picture, sound, format })
    }
}

/// How long a film without an end really is, in microseconds: everything in it is looked at once.
pub fn measure(p: &Path) -> i64 {
    let Ok(i) = Input::open(p) else { return 0 };
    unsafe {
        let start = i.start();
        let q = sys::av_packet_alloc();
        let mut end = 0;
        let list: Vec<_> = i.streams().iter().map(|s| (**s).time_base).collect();
        while sys::av_read_frame(i.0, q) >= 0 {
            if (*q).pts != NONE && let Some(tb) = list.get((*q).stream_index as usize) { end = end.max(us((*q).pts + (*q).duration.max(0), *tb) - start); }
            sys::av_packet_unref(q);
        }
        let mut q = q;
        sys::av_packet_free(&mut q);
        end
    }
}
/// Whether a Matroska file ends before the place it says it ends at.
pub fn cut_off(p: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(p) else { return false };
    let real = f.metadata().map_or(0, |m| m.len());
    let mut b = [0u8; 4096];
    let n = f.read(&mut b).unwrap_or(0);
    // The segment: its number, then its length in eight bytes. All ones means that nobody came back to write it.
    let Some(i) = b[..n].windows(4).position(|w| w == [0x18, 0x53, 0x80, 0x67]) else { return false };
    if i + 12 > n || b[i + 4] != 0x01 { return false; }
    let len = u64::from_be_bytes(b[i + 4..i + 12].try_into().unwrap()) & 0x00ff_ffff_ffff_ffff;
    len == 0x00ff_ffff_ffff_ffff || i as u64 + 12 + len > real + 1024
}
