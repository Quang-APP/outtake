use crate::{probe::Input, *};
use std::ffi::c_int;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default)]
pub struct Want { /// Let the graphics card read it when it can.
    pub card: bool, /// Shrink to fit into this, for thumbnails and for measuring.
    pub fit: Option<(usize, usize)>, /// How many threads may work on it; 0 is as many as make sense.
    pub threads: usize, /// Always red, green and blue.
    pub rgba: bool }

/// Reads the pictures of one file. Going forward is cheap, going back starts at the last whole picture.
pub struct Reader {
    path: PathBuf, want: Want, stream: usize,
    input: Input, codec: *mut sys::AVCodecContext, tb: sys::AVRational, start: i64,
    packet: *mut sys::AVPacket, sws: *mut sys::SwsContext, shape: (i32, i32, i32, i32, i32),
    pub card: Option<Card>, drained: bool, got: bool, cur: Option<Frame>, next: Option<Frame>, ended: bool,
    step: i64, sar: f64, strict: bool,
}
unsafe impl Send for Reader {}

unsafe extern "C" fn choose(c: *mut sys::AVCodecContext, list: *const sys::AVPixelFormat) -> sys::AVPixelFormat {
    unsafe {
        let want = (*c).opaque as isize as i32;
        let mut p = list;
        while *p as i32 != -1 { if *p as i32 == want { return *p; } p = p.add(1); }
        sys::avcodec_default_get_format(c, list)
    }
}

impl Reader {
    pub fn open(path: &Path, want: Want) -> Result<Reader> {
        let input = Input::open(path)?;
        let stream = input.streams().iter().position(|s| unsafe { let s = &**s; (*s.codecpar).codec_type == sys::AVMEDIA_TYPE_VIDEO && s.disposition & sys::AV_DISPOSITION_ATTACHED_PIC as c_int == 0 }).ok_or(Error("no picture".into()))?;
        if want.card {
            for &k in cards() {
                let Ok(b) = card(k) else { continue };
                if let Ok(r) = Self::with(path, want, stream, Input::open(path)?, Some((k, b))) { return Ok(r); }
            }
        }
        Self::with(path, want, stream, input, None)
    }
    pub fn strict(mut self) -> Self { self.strict = true; self }
    fn with(path: &Path, want: Want, stream: usize, input: Input, on: Option<(Card, &'static Buf)>) -> Result<Reader> {
        unsafe {
            for (n, s) in input.streams().iter().enumerate() { if n != stream { (**s).discard = sys::AVDISCARD_ALL; } }
            let s = &**input.streams().get(stream).ok_or(Error("no picture".into()))?;
            let par = &*s.codecpar;
            let mut dec = sys::avcodec_find_decoder(par.codec_id);
            // The built-in AV1 decoder works only with a card.
            if par.codec_id == sys::AV_CODEC_ID_AV1 { dec = sys::avcodec_find_decoder_by_name(if on.is_some() { c"av1".as_ptr() } else { c"libdav1d".as_ptr() }); }
            // Films one can see through: only libvpx reads how solid they are.
            if !sys::av_dict_get(s.metadata, c"alpha_mode".as_ptr(), null(), 0).is_null() {
                let d = sys::avcodec_find_decoder_by_name(if par.codec_id == sys::AV_CODEC_ID_VP8 { c"libvpx".as_ptr() } else { c"libvpx-vp9".as_ptr() });
                if !d.is_null() && (*d).id == par.codec_id { if on.is_some() { return err("the card can't see through films"); } dec = d; }
            }
            if dec.is_null() { return err("this kind of video can't be read"); }
            if let Some((k, _)) = on {
                let mut i = 0;
                loop {
                    let h = sys::avcodec_get_hw_config(dec, i);
                    if h.is_null() { return err("the card can't read this kind"); }
                    if (*h).device_type == k.kind() && (*h).methods & sys::AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX as c_int != 0 { break; }
                    i += 1;
                }
            }
            let codec = sys::avcodec_alloc_context3(dec);
            let sar = if par.sample_aspect_ratio.num > 0 && par.sample_aspect_ratio.den > 0 { par.sample_aspect_ratio.num as f64 / par.sample_aspect_ratio.den as f64 } else { 1.0 };
            let fps = { let r = s.avg_frame_rate; if r.num > 0 && r.den > 0 { r.num as f64 / r.den as f64 } else { 30.0 } };
            let r = Reader { path: path.into(), want, stream, tb: s.time_base, start: input.start(), input, codec, packet: sys::av_packet_alloc(), sws: null_mut(), shape: (0, 0, 0, 0, 0), card: on.map(|c| c.0), drained: false, got: false, cur: None, next: None, ended: false, step: (1e6 / fps) as i64, sar, strict: false };
            ok(sys::avcodec_parameters_to_context(codec, par))?;
            (*codec).pkt_timebase = r.tb;
            if let Some((k, b)) = on {
                (*codec).hw_device_ctx = b.again();
                (*codec).opaque = k.pixels() as isize as *mut _;
                (*codec).get_format = Some(choose);
                (*codec).extra_hw_frames = 4;
                (*codec).thread_count = 1;
            } else {
                let n = std::thread::available_parallelism().map_or(4, |n| n.get());
                (*codec).thread_count = if want.threads > 0 { want.threads } else { n.clamp(1, 8) } as c_int;
                (*codec).thread_type = (sys::FF_THREAD_FRAME | sys::FF_THREAD_SLICE) as c_int;
            }
            ok(sys::avcodec_open2(codec, dec, null_mut()))?;
            Ok(r)
        }
    }
    /// The next picture in the order they are shown.
    fn decode(&mut self, until: i64) -> Result<Option<Frame>> {
        match self.pull(until) {
            Err(_) | Ok(None) if self.card.is_some() && !self.got => {
                // The card said yes and then couldn't. Once more without it.
                let t = self.cur.as_ref().map_or(0, |c| c.t);
                let mut new = Self::with(&self.path.clone(), self.want, self.stream, Input::open(&self.path)?, None)?;
                new.strict = self.strict; *self = new;
                if t > 0 || until > 0 { self.seek(until.max(0))?; }
                self.pull(until)
            }
            r => r,
        }
    }
    fn pull(&mut self, until: i64) -> Result<Option<Frame>> {
        unsafe {
            let raw = Raw::new();
            loop {
                let r = sys::avcodec_receive_frame(self.codec, raw.0);
                if r >= 0 { self.got = true; return self.finish(raw).map(Some); }
                if r == EOF { return Ok(None); }
                if r != AGAIN { return Err(say(r)); }
                if self.drained { return Ok(None); }
                loop {
                    let r = sys::av_read_frame(self.input.0, self.packet);
                    if r < 0 {
                        if self.strict && r != EOF { return Err(say(r)); }
                        // A recording that was cut off ends with an error, which is an end like any other.
                        self.drained = true;
                        sys::avcodec_send_packet(self.codec, null());
                        break;
                    }
                    if (*self.packet).stream_index as usize != self.stream { sys::av_packet_unref(self.packet); continue; }
                    // Pictures that nothing else leans on needn't be read on the way to a later one.
                    let t = self.us((*self.packet).pts);
                    (*self.codec).skip_frame = if t != NONE && t < until.saturating_sub(150_000) { sys::AVDISCARD_NONREF } else { sys::AVDISCARD_DEFAULT };
                    let r = sys::avcodec_send_packet(self.codec, self.packet);
                    sys::av_packet_unref(self.packet);
                    if r < 0 && r != AGAIN && (self.strict || self.card.is_some() && !self.got) { return Err(say(r)); }
                    break;
                }
            }
        }
    }
    fn us(&self, t: i64) -> i64 { if t == NONE { NONE } else { unsafe { sys::av_rescale_q(t, self.tb, US) - self.start } } }
    fn finish(&mut self, raw: Raw) -> Result<Frame> {
        unsafe {
            let mut raw = raw;
            if !(*raw.0).hw_frames_ctx.is_null() {
                let soft = Raw::new();
                ok(sys::av_hwframe_transfer_data(soft.0, raw.0, 0))?;
                sys::av_frame_copy_props(soft.0, raw.0);
                raw = soft;
            }
            let f = raw.get();
            let t = f.best_effort_timestamp;
            let t = if t == NONE { self.next.as_ref().or(self.cur.as_ref()).map_or(0, |c| c.t + self.step) } else { self.us(t) };
            let long = if f.duration > 0 { sys::av_rescale_q(f.duration, self.tb, US) } else { self.step };
            let d = &*sys::av_pix_fmt_desc_get(f.format as _);
            let alpha = d.flags & sys::AV_PIX_FMT_FLAG_ALPHA as u64 != 0 || f.format == sys::AV_PIX_FMT_PAL8 as i32;
            let rgb = d.flags & sys::AV_PIX_FMT_FLAG_RGB as u64 != 0;
            let full = f.color_range == sys::AVCOL_RANGE_JPEG || matches!(f.format, x if x == sys::AV_PIX_FMT_YUVJ420P as i32 || x == sys::AV_PIX_FMT_YUVJ422P as i32 || x == sys::AV_PIX_FMT_YUVJ444P as i32);
            let matrix = match f.colorspace { x if x == sys::AVCOL_SPC_BT709 => 709, x if x == sys::AVCOL_SPC_BT2020_NCL || x == sys::AVCOL_SPC_BT2020_CL => 2020, x if x == sys::AVCOL_SPC_SMPTE170M || x == sys::AVCOL_SPC_BT470BG => 601, _ => if full && (*self.codec).codec_id == sys::AV_CODEC_ID_MJPEG { 601 } else if f.height >= 720 || f.width >= 1280 { 709 } else { 601 } };
            let curve = match f.color_trc { x if x == sys::AVCOL_TRC_SMPTE2084 => Curve::Pq, x if x == sys::AVCOL_TRC_ARIB_STD_B67 => Curve::Hlg, _ => Curve::Sdr };
            let whole = d.log2_chroma_w == 0 && d.nb_components >= 3;
            let (pixels, to) = if alpha || rgb || whole || self.want.rgba { (Pixels::Rgba, sys::AV_PIX_FMT_RGBA) } else if d.comp[0].depth > 8 { (Pixels::P010, sys::AV_PIX_FMT_P010LE) } else { (Pixels::Nv12, sys::AV_PIX_FMT_NV12) };
            let (mut w, mut h) = ((f.width as f64 * self.sar).round() as i32, f.height);
            // Stretched pixels are straightened by the renderer, which knows how large the picture is; here only when shrinking.
            if self.want.fit.is_none() { w = f.width; }
            if let Some((fw, fh)) = self.want.fit { let k = (fw as f64 / w as f64).min(fh as f64 / h as f64).min(1.0); w = ((w as f64 * k / 2.0).round() as i32 * 2).max(2); h = ((h as f64 * k / 2.0).round() as i32 * 2).max(2); }
            if f.format != to as i32 || w != f.width || h != f.height {
                let shape = (f.format, f.width, f.height, w, h);
                if self.sws.is_null() || self.shape != shape {
                    sys::sws_freeContext(self.sws);
                    self.sws = sys::sws_getContext(f.width, f.height, f.format as _, w, h, to, (if self.want.fit.is_some() { sys::SWS_AREA } else { sys::SWS_BICUBIC }) as c_int | if self.want.rgba { (sys::SWS_FULL_CHR_H_INT | sys::SWS_ACCURATE_RND) as c_int } else { 0 }, null_mut(), null_mut(), null());
                    self.shape = shape;
                    if self.sws.is_null() { return err("this kind of picture can't be read"); }
                    if !rgb && pixels == Pixels::Rgba {
                        let m = sys::sws_getCoefficients(match matrix { 601 => sys::SWS_CS_ITU601, 2020 => sys::SWS_CS_BT2020, _ => sys::SWS_CS_ITU709 } as c_int);
                        sys::sws_setColorspaceDetails(self.sws, m, full as c_int, sys::sws_getCoefficients(sys::SWS_CS_DEFAULT as c_int), 1, 0, 1 << 16, 1 << 16);
                    }
                }
                let out = Raw::picture(to as i32, w as usize, h as usize)?;
                ok(sys::sws_scale(self.sws, f.data.as_ptr() as *const *const u8, f.linesize.as_ptr(), 0, f.height, (*out.0).data.as_ptr(), (*out.0).linesize.as_ptr()))?;
                raw = out;
            }
            Ok(Frame { raw: Arc::new(raw), t, long, w: w as usize, h: h as usize, pixels, full, matrix, curve })
        }
    }
    pub fn seek(&mut self, t: i64) -> Result<()> {
        unsafe {
            let ts = sys::av_rescale_q(t + self.start, US, self.tb);
            if sys::av_seek_frame(self.input.0, self.stream as c_int, ts, sys::AVSEEK_FLAG_BACKWARD as c_int) < 0 { let r = sys::av_seek_frame(self.input.0, self.stream as c_int, 0, (sys::AVSEEK_FLAG_BACKWARD | sys::AVSEEK_FLAG_ANY) as c_int); if self.strict && r < 0 { return Err(say(r)); } }
            sys::avcodec_flush_buffers(self.codec);
        }
        (self.cur, self.next, self.drained, self.ended) = (None, None, false, false);
        Ok(())
    }
    /// Straight ahead, one after the other.
    pub fn forward(&mut self) -> Result<Option<Frame>> {
        if let Some(f) = self.next.take() { self.cur = Some(f.clone()); return Ok(Some(f)); }
        if self.ended { return Ok(None); }
        let f = self.decode(NONE)?;
        self.ended = f.is_none();
        if f.is_some() { self.cur = f.clone(); }
        Ok(f)
    }
    /// The picture that is on the screen at this time. Before the first one it is the first, after the last one the last.
    pub fn at(&mut self, t: i64) -> Result<Option<Frame>> { self.at_or(t, || false) }
    /// The same, but gives up (with what it has) as soon as nobody waits for it any more.
    pub fn at_or(&mut self, t: i64, stop: impl Fn() -> bool) -> Result<Option<Frame>> {
        let far = 1_200_000.max(self.step * 12);
        let here = self.cur.as_ref().map(|c| c.t);
        let ahead = self.next.as_ref().map(|c| c.t);
        match here {
            Some(c) if c <= t && (ahead.is_some_and(|n| t < n) || self.ended) => return Ok(self.cur.clone()),
            Some(c) if c <= t && t - c <= far => {}
            None if t <= far && !self.ended && self.next.is_none() && !self.got => {}
            _ => self.seek(t)?,
        }
        loop {
            if self.next.is_none() && !self.ended { let f = self.decode(t)?; self.ended = f.is_none(); self.next = f; }
            match &self.next {
                Some(n) if n.t <= t || self.cur.is_none() => self.cur = self.next.take(),
                _ => return Ok(self.cur.clone()),
            }
            if stop() { return Ok(self.cur.clone()); }
        }
    }
    /// The nearest picture that stands alone: quick, for thumbnails and for pulling the playhead.
    pub fn near(&mut self, t: i64) -> Result<Option<Frame>> {
        self.seek(t)?;
        self.cur = self.decode(NONE)?;
        Ok(self.cur.clone())
    }
    pub fn step(&self) -> i64 { self.step }
}
impl Drop for Reader { fn drop(&mut self) { unsafe { sys::avcodec_free_context(&mut self.codec); sys::av_packet_free(&mut self.packet); sys::sws_freeContext(self.sws); } } }
