//! Private, short-lived native media worker. It never starts the GUI or capture.
use outtake_core::{Media, Project, from_secs, secs, us};
use outtake_engine::{export, import, speech, tools};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

fn get<T: serde::de::DeserializeOwned>(r: &Value, k: &str) -> Result<T, String> {
    serde_json::from_value(r[k].clone()).map_err(|e| format!("{k}: {e}"))
}
fn run(dir: &Path, r: &Value, cancelled: &Arc<AtomicBool>) -> Result<Value, String> {
    match r["op"].as_str().ok_or("Missing operation")? {
        "probe" => {
            let p: PathBuf = get(r, "path")?;
            if !import::known(&p) {
                return Err("Unsupported media extension".into());
            }
            let m: Media = import::look(&p)?;
            Ok(json!({"media":m,"duration":secs(m.long)}))
        }
        "audio_analyze" => {
            let p: PathBuf = get(r, "path")?;
            let stream: usize = get(r, "stream")?;
            let start: f64 = get(r, "start")?;
            let end: f64 = get(r, "end")?;
            if !start.is_finite()
                || !end.is_finite()
                || start < 0.
                || end <= start
                || end - start > 120.
            {
                return Err("Invalid analysis range".into());
            }
            let mut listener = outtake_ff::Listener::open(&p, stream).map_err(|e| e.to_string())?;
            listener
                .seek((start * 48000.0).round() as i64)
                .map_err(|e| e.to_string())?;
            let mut remain = ((end - start) * 48000.).round() as usize;
            let mut block = vec![0.0f32; 8192];
            let mut count = 0u64;
            let mut clipped = 0u64;
            let mut peak = 0f32;
            let mut power = 0f64;
            while remain > 0 {
                if cancelled.load(Ordering::Relaxed){return Err("Media worker exceeded time limit".into());}
                let want = remain.min(block.len() / 2);
                let n = listener
                    .read(&mut block[..want * 2])
                    .map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                remain -= n;
                for x in &block[..n * 2] {
                    if !x.is_finite() {
                        return Err("Non-finite decoded sample".into());
                    }
                    count += 1;
                    peak = peak.max(x.abs());
                    power += f64::from(*x) * f64::from(*x);
                    if x.abs() >= 0.999 {
                        clipped += 1;
                    }
                }
            }
            if count == 0 {
                return Err("No audio samples in range".into());
            }
            let rms = (power / count as f64).sqrt();
            let db = |x: f64| if x > 0. { Some(20. * x.log10()) } else { None };
            Ok(
                json!({"sample_rate":48000,"channels":2,"analyzed_seconds":count as f64/96000.,"peak":peak,"rms":rms,"peak_dbfs":db(peak as f64),"rms_dbfs":db(rms),"near_full_scale_samples":clipped,"sample_count":count,"near_full_scale_fraction":clipped as f64/count as f64,"note":"Resampled stereo source analysis; not true-peak/LUFS or project mix analysis."}),
            )
        }
        "srt_read" => {
            let p: PathBuf = get(r, "path")?;
            let mut b = vec![];
            fs::File::open(p)
                .map_err(|e| e.to_string())?
                .take(2 * 1024 * 1024 + 1)
                .read_to_end(&mut b)
                .map_err(|e| e.to_string())?;
            if b.len() > 2 * 1024 * 1024 {
                return Err("SRT exceeds 2 MiB".into());
            }
            let s = std::str::from_utf8(&b).map_err(|e| e.to_string())?;
            Ok(json!({"lines":speech::read_srt(s)}))
        }
        "helper" => {
            let mut p: Project = get(r, "project")?;
            let h = &r["helper"];
            let result = match h["kind"].as_str().ok_or("No helper kind")? {
                "punch" => {
                    tools::punch(&mut p, get(h, "clip_id")?, get(h, "at")?);
                    json!({})
                }
                "compare" => {
                    let labels: [String; 2] = get(h, "labels")?;
                    json!({"after_clip_id":tools::compare(&mut p,get(h,"before_id")?,get(h,"after_id")?,[&labels[0],&labels[1]]).ok_or("Could not compare")?})
                }
                "reshape" => {
                    tools::reshape(
                        &mut p,
                        get(h, "width")?,
                        get(h, "height")?,
                        &Default::default(),
                    );
                    json!({})
                }
                "zoom_to" => {
                    let clicks: Vec<[f64; 3]> = get(h, "clicks")?;
                    let clicks = clicks
                        .into_iter()
                        .map(|c| (from_secs(c[0]), c[1] as f32, c[2] as f32))
                        .collect::<Vec<_>>();
                    json!({"zoom_groups":tools::zoom_to(&mut p,get(h,"clip_id")?,&clicks,get(h,"strength")?)})
                }
                _ => return Err("Unknown helper".into()),
            };
            Ok(json!({"project":p,"result":result}))
        }
        "analysis" => {
            let p: PathBuf = get(r, "path")?;
            let stream: usize = get(r, "stream")?;
            let start: f64 = get(r, "start")?;
            let end: f64 = get(r, "end")?;
            let tell = |x: f32| {
                let tmp = dir.join("progress.new");
                if fs::write(&tmp, json!({"fraction":x}).to_string()).is_ok() {
                    let _ = fs::rename(tmp, dir.join("progress.json"));
                }
            };
            let result = match r["kind"].as_str().ok_or("Missing analysis kind")? {
                "silence" => {
                    json!({"quiet_ranges_seconds":outtake_sound::listen::silences(&p,stream,get(r,"below_db")?,get(r,"least_seconds")?,get(r,"room_seconds")?).ok_or("Could not detect silence")?})
                }
                "beats" => {
                    let (bpm, beats) = outtake_sound::listen::beats(&p, stream)
                        .ok_or("Insufficient audio for beat estimation")?;
                    json!({"bpm_estimate":bpm,"beat_seconds":beats})
                }
                "motion" => {
                    json!({"points":tools::action(&p,us(from_secs(start)),us(from_secs(end)),&||cancelled.load(Ordering::Relaxed),&tell).ok_or("Could not analyze motion")?,"units":"[source microseconds, horizontal normalized coordinate, confidence]"})
                }
                "track" => {
                    let point: [f32; 2] = get(r, "point")?;
                    json!({"points":tools::track(&p,us(from_secs(start)),us(from_secs(end)),(point[0],point[1]),&||cancelled.load(Ordering::Relaxed),&tell).ok_or("Could not track point")?,"units":"[source microseconds, normalized x, normalized y]"})
                }
                "transcribe" => {
                    let model: Option<String> = get(r, "model")?;
                    let model=speech::MODELS.iter().find(|m|model.as_ref().is_none_or(|s|s==m.id)&&m.here()).ok_or("No matching installed Whisper model; install one through the Outtake GUI first")?;
                    let lang: String = get(r, "language")?;
                    let words =
                        speech::hear(model, &p, stream, &[(start, end)], &lang, &tell, &|| cancelled.load(Ordering::Relaxed))?;
                    json!({"model":model.id,"words":words.into_iter().map(|w|json!({"text":w.s,"start":w.from,"end":w.to,"sentence_end":w.end})).collect::<Vec<_>>()})
                }
                _ => return Err("Unknown analysis kind".into()),
            };
            Ok(json!({"analysis":r["kind"],"result":result}))
        }
        "render" => {
            let p: Project = get(r, "project")?;
            let mut o: export::Order = get(r, "order")?;
            o.path = get(r, "output")?;
            let progress = Arc::new(export::Progress::default());
            let done = Arc::new(AtomicBool::new(false));
            let pr = progress.clone();
            let ended = done.clone(); let timed_out=cancelled.clone();
            let d = dir.to_path_buf();
            let report = std::thread::spawn(move || {
                while !ended.load(Ordering::Relaxed) {
                    if timed_out.load(Ordering::Relaxed){pr.stop.store(true,Ordering::Relaxed);}
                    let v = json!({"done":pr.done.load(Ordering::Relaxed),"total":pr.all.load(Ordering::Relaxed),"encoder":pr.maker.lock().ok().map(|v|v.clone())});
                    if let Ok(b) = serde_json::to_vec(&v) {
                        let tmp = d.join("progress.new");
                        if fs::write(&tmp, b).is_ok() {
                            let _ = fs::rename(tmp, d.join("progress.json"));
                        }
                    }
                    std::thread::park_timeout(Duration::from_millis(150));
                }
            });
            let r = if o.kind == export::Kind::Sound {
                export::run_audio(&p, &o, &progress)
            } else {
                outtake_render::Gpu::alone().and_then(|g| export::run(&g, &p, &o, &progress))
            };
            done.store(true, Ordering::Relaxed);
            report.thread().unpark();
            let _ = report.join();
            r?;
            Ok(
                json!({"kind":o.kind,"width":o.w,"height":o.h,"fps":o.fps,"encoder":progress.maker.lock().ok().map(|x|x.clone()),"encoder_fallbacks":progress.refused.lock().ok().map(|x|x.clone()),"frames_or_chunks":progress.done.load(Ordering::Relaxed)}),
            )
        }
        _ => Err("Unknown native worker operation".into()),
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("Missing private request directory")?;
    #[cfg(windows)] {
        let until=std::time::Instant::now()+Duration::from_secs(10);
        while !dir.join("windows-start").is_file() { if std::time::Instant::now()>=until { return Err("Media broker did not establish process ownership".into()); } std::thread::sleep(Duration::from_millis(10)); }
    }
    outtake_ff::hush();
    let req: Value = serde_json::from_slice(&fs::read(dir.join("request.json"))?)?;
    // The timeout applies even if the host never polls status.
    let timeout = req["__timeout_secs"].as_u64().unwrap_or(30).clamp(1, 7200);
    let cancelled=Arc::new(AtomicBool::new(false)); let clock=cancelled.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(timeout));
        clock.store(true,Ordering::Relaxed);
        // Give cooperative cancellation a chance to reap a helper and close files.
        // A hard timeout remains for a stalled decoder.
        std::thread::sleep(Duration::from_millis(750));
        #[cfg(unix)]
        unsafe {
            if libc::getpgrp() == libc::getpid() {
                libc::kill(0, libc::SIGKILL);
            }
        }
        std::process::exit(124);
    });
    let result = std::panic::catch_unwind(|| run(&dir, &req, &cancelled))
        .unwrap_or_else(|_| Err("Native worker failed; no result published".into()));
    let result=if cancelled.load(Ordering::Relaxed){Err("Media worker exceeded time limit".into())}else{result};
    let (mut response, status) = match result {
        Ok(v) => (v, 0),
        Err(e) => (json!({"error":e}), 1),
    };
    response["ok"] = json!(status == 0);
    fs::write(dir.join("result.json"), serde_json::to_vec(&response)?)?;
    std::process::exit(status);
}
