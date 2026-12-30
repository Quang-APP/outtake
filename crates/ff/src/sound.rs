use crate::{probe::Input, *};
use std::ptr::{null, null_mut};

pub const RATE: i64 = 48_000;

/// Reads the sound of a file as pairs of numbers, left and right, 48,000 a second.
pub struct Listener {
    input: Input, stream: usize, codec: *mut sys::AVCodecContext, swr: *mut sys::SwrContext, from: (i32, i32, i32), tb: sys::AVRational, start: i64,
    packet: *mut sys::AVPacket, buf: Vec<f32>, at: usize, /// Where the next sample that is handed out belongs.
    pos: i64, drop: i64, synced: bool, drained: bool, flushed: bool, strict: bool,
}
unsafe impl Send for Listener {}
impl Listener {
    pub fn open(path: &Path, stream: usize) -> Result<Listener> {
        let input = Input::open(path)?;
        unsafe {
            for (n, s) in input.streams().iter().enumerate() { if n != stream { (**s).discard = sys::AVDISCARD_ALL; } }
            let s = &**input.streams().get(stream).ok_or(Error("no sound".into()))?;
            let par = &*s.codecpar;
            if par.codec_type != sys::AVMEDIA_TYPE_AUDIO { return err("no sound"); }
            let dec = sys::avcodec_find_decoder(par.codec_id);
            if dec.is_null() { return err("this kind of sound can't be read"); }
            let codec = sys::avcodec_alloc_context3(dec);
            let l = Listener { stream, codec, swr: null_mut(), from: (0, 0, 0), tb: s.time_base, start: input.start(), input, packet: sys::av_packet_alloc(), buf: vec![], at: 0, pos: 0, drop: 0, synced: false, drained: false, flushed: false, strict: false };
            ok(sys::avcodec_parameters_to_context(codec, par))?;
            (*codec).pkt_timebase = l.tb;
            ok(sys::avcodec_open2(codec, dec, null_mut()))?;
            Ok(l)
        }
    }
    pub fn strict(mut self) -> Self { self.strict = true; self }
    fn fill(&mut self) -> Result<bool> {
        unsafe {
            let raw = Raw::new();
            self.buf.clear();
            self.at = 0;
            loop {
                let r = sys::avcodec_receive_frame(self.codec, raw.0);
                if r >= 0 {
                    let f = raw.get();
                    if !self.synced {
                        self.synced = true;
                        let t = f.best_effort_timestamp;
                        let t = if t == NONE { 0 } else { sys::av_rescale_q(t, self.tb, US) - self.start };
                        let mut there = (t * RATE + 500_000).div_euclid(1_000_000);
                        // Some files count time in thousandths. Pieces of equal length say more exactly where this one lies.
                        let n = f.nb_samples as i64;
                        if f.sample_rate as i64 == RATE && n > 100 && self.tb.num as i64 * RATE > self.tb.den as i64 { let k = (there + n / 2).div_euclid(n) * n; if (k - there).abs() <= 49 { there = k; } }
                        // Sound may begin a little before or after the wanted place.
                        if there <= self.pos { self.drop = self.pos - there; } else if there - self.pos < RATE * 3600 * 12 { self.buf.resize(((there - self.pos).min(RATE * 60) * 2) as usize, 0.0); }
                    }
                    let shape = (f.sample_rate, f.format, f.ch_layout.nb_channels);
                    if self.swr.is_null() || shape != self.from {
                        sys::swr_free(&mut self.swr);
                        let mut out: sys::AVChannelLayout = std::mem::zeroed();
                        sys::av_channel_layout_default(&mut out, 2);
                        ok(sys::swr_alloc_set_opts2(&mut self.swr, &out, sys::AV_SAMPLE_FMT_FLT, RATE as i32, &f.ch_layout, f.format as _, f.sample_rate, 0, null_mut()))?;
                        // One voice should be as loud on both sides as it was in the middle.
                        if shape.2 == 1 { let m = [1.0f64, 1.0]; sys::swr_set_matrix(self.swr, m.as_ptr(), 1); }
                        ok(sys::swr_init(self.swr))?;
                        self.from = shape;
                    }
                    self.convert(f.extended_data as *const *const u8, f.nb_samples)?;
                    if !self.buf.is_empty() { return Ok(true); }
                    continue;
                }
                if r == EOF || self.drained && r == AGAIN {
                    if self.flushed || self.swr.is_null() { return Ok(false); }
                    self.flushed = true;
                    self.convert(null(), 0)?;
                    return Ok(!self.buf.is_empty());
                }
                if r != AGAIN { if self.strict { return Err(say(r)); } continue; }
                loop {
                    let r = sys::av_read_frame(self.input.0, self.packet);
                    if r < 0 { if self.strict && r != EOF { return Err(say(r)); } self.drained = true; sys::avcodec_send_packet(self.codec, null()); break; }
                    if (*self.packet).stream_index as usize != self.stream { sys::av_packet_unref(self.packet); continue; }
                    // A damaged piece is left out; the rest goes on.
                    let r = sys::avcodec_send_packet(self.codec, self.packet);
                    sys::av_packet_unref(self.packet);
                    if self.strict && r < 0 && r != AGAIN { return Err(say(r)); }
                    break;
                }
            }
        }
    }
    fn convert(&mut self, data: *const *const u8, n: i32) -> Result<()> {
        unsafe {
            let room = sys::swr_get_out_samples(self.swr, n).max(0) as usize + 32;
            let was = self.buf.len();
            self.buf.resize(was + room * 2, 0.0);
            let out = [self.buf.as_mut_ptr().add(was) as *mut u8];
            let got = ok(sys::swr_convert(self.swr, out.as_ptr() as _, room as i32, data as _, n))? as usize;
            self.buf.truncate(was + got * 2);
            let cut = (self.drop.max(0) as usize).min(self.buf.len() / 2);
            self.buf.drain(..cut * 2);
            self.drop -= cut as i64;
        }
        Ok(())
    }
    /// Goes to this sample, exactly.
    pub fn seek(&mut self, sample: i64) -> Result<()> {
        let sample = sample.max(0);
        // Just ahead: read on instead of jumping.
        let d = sample - self.pos;
        if (0..RATE).contains(&d) && self.synced { let mut b = vec![0.0; d as usize * 2]; self.read(&mut b)?; self.pos = sample; return Ok(()); }
        unsafe {
            // Some kinds need what came a moment before to sound right.
            let ts = sys::av_rescale_q(((sample - RATE / 10).max(0) * 1_000_000) / RATE + self.start, US, self.tb);
            if sys::av_seek_frame(self.input.0, self.stream as i32, ts, sys::AVSEEK_FLAG_BACKWARD as i32) < 0 { let r = sys::av_seek_frame(self.input.0, self.stream as i32, 0, (sys::AVSEEK_FLAG_BACKWARD | sys::AVSEEK_FLAG_ANY) as i32); if self.strict && r < 0 { return Err(say(r)); } }
            sys::avcodec_flush_buffers(self.codec);
            if !self.swr.is_null() { sys::swr_close(self.swr); sys::swr_init(self.swr); }
        }
        self.buf.clear();
        (self.at, self.pos, self.drop, self.synced, self.drained, self.flushed) = (0, sample, 0, false, false, false);
        Ok(())
    }
    /// Fills as much as there is and says how many pairs that was.
    pub fn read(&mut self, out: &mut [f32]) -> Result<usize> {
        let mut n = 0;
        while n < out.len() {
            if self.at >= self.buf.len() && !self.fill()? { break; }
            let k = (self.buf.len() - self.at).min(out.len() - n);
            out[n..n + k].copy_from_slice(&self.buf[self.at..self.at + k]);
            self.at += k;
            n += k;
        }
        self.pos += n as i64 / 2;
        Ok(n / 2)
    }
    pub fn pos(&self) -> i64 { self.pos }
}
impl Drop for Listener { fn drop(&mut self) { unsafe { sys::avcodec_free_context(&mut self.codec); sys::av_packet_free(&mut self.packet); sys::swr_free(&mut self.swr); } } }
