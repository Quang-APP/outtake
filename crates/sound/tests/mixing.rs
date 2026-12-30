use outtake_core::*;
use outtake_sound::{RATE, listen, made, mix::{Mixer, STEP}};
use std::{path::PathBuf, sync::Arc};

fn at(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("outtake-sound-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d.join(n) }
fn wav(n: &str, secs: f32, f: impl Fn(f32) -> f32) -> PathBuf { let p = at(n); let x: Vec<f32> = (0..(secs * RATE as f32) as usize).flat_map(|i| { let s = f(i as f32 / RATE as f32); [s, s] }).collect(); made::write(&p, &x).unwrap(); p }
fn project(p: &PathBuf, secs: f64) -> (Project, Id) {
    let mut q = Project::new("x", 1920, 1080, Fps::new(60));
    let m = q.add_media(Media { id: 0, path: p.to_string_lossy().into(), near: String::new(), kind: MediaKind::Sound, long: from_secs(secs), w: 0, h: 0, turn: 0, fps: None, alpha: false, gop: 0, codec: String::new(), sounds: vec![Voice { stream: 0, name: String::new() }], take: None });
    let c = q.add_file(m, 0, None, None)[0];
    (q, c)
}
fn all(q: &Project, n: usize) -> Vec<f32> { let mut v = vec![]; Mixer::new(Arc::new(q.clone())).stretch(0, &mut v, n); v }
fn hz(x: &[f32]) -> f32 { let l: Vec<f32> = x.chunks_exact(2).map(|p| p[0]).collect(); let n = l.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count(); n as f32 * RATE as f32 / l.len() as f32 }

#[test]
fn a_plain_clip_comes_out_as_it_is() {
    let f = |t: f32| (t * 440.0 * std::f32::consts::TAU).sin() * 0.4;
    let p = wav("a.wav", 3.0, f);
    let (q, _) = project(&p, 3.0);
    let v = all(&q, RATE * 3);
    let d = outtake_sound::effects::Lid::DELAY;
    for i in (2000..RATE * 3 - 2000).step_by(501) { let e = (v[(i + d) * 2] - f(i as f32 / RATE as f32)).abs(); assert!(e < 2e-3, "{i}: {e}"); }
}
#[test]
fn a_cut_leaves_no_gap_and_no_crack() {
    let p = wav("b.wav", 4.0, |t| (t * 200.0 * std::f32::consts::TAU).sin() * 0.5);
    let (mut q, c) = project(&p, 4.0);
    let whole = all(&q, RATE * 4);
    q.split(&[c], from_secs(1.2345));
    let cut = all(&q, RATE * 4);
    // Only within the few thousandths around the cut may it differ.
    let k = (1.2345 * RATE as f64) as usize;
    let off: Vec<usize> = (0..RATE * 4).filter(|i| (whole[i * 2] - cut[i * 2]).abs() > 2e-3).collect();
    assert!(off.iter().all(|i| i.abs_diff(k) < 400), "{:?}", off.iter().filter(|i| i.abs_diff(k) >= 400).take(5).collect::<Vec<_>>());
}
#[test]
fn faster_keeps_the_height_or_not_as_wished() {
    let p = wav("c.wav", 6.0, |t| (t * 300.0 * std::f32::consts::TAU).sin() * 0.5);
    for (rate, pitch, want) in [(2.0, true, 300.0), (2.0, false, 600.0), (0.5, true, 300.0), (0.5, false, 150.0)] {
        let (mut q, c) = project(&p, 6.0);
        q.pace(&[c], rate);
        q.clip_mut(c).unwrap().pitch = pitch;
        let v = all(&q, RATE * 2);
        let h = hz(&v[RATE / 2 * 2..RATE * 3 / 2 * 2]);
        assert!((h - want).abs() < want * 0.03, "{rate} {pitch}: {h} instead of {want}");
    }
}
#[test]
fn backwards_ends_with_the_beginning() {
    let p = wav("d.wav", 2.0, |t| if t < 0.5 { 0.0 } else { (t * 300.0 * std::f32::consts::TAU).sin() * 0.5 });
    let (mut q, c) = project(&p, 2.0);
    q.clip_mut(c).unwrap().back = true;
    let v = all(&q, RATE * 2);
    let loud = |a: f32, b: f32| v[(a * RATE as f32) as usize * 2..(b * RATE as f32) as usize * 2].iter().fold(0f32, |m, x| m.max(x.abs()));
    assert!(loud(0.2, 1.4) > 0.45 && loud(1.55, 1.95) < 0.01, "{} {}", loud(0.2, 1.4), loud(1.55, 1.95));
}
#[test]
fn music_steps_back_while_somebody_speaks() {
    let music = wav("m.wav", 4.0, |t| (t * 110.0 * std::f32::consts::TAU).sin() * 0.4);
    let (mut q, _) = project(&music, 4.0);
    let talk = wav("t.wav", 4.0, |t| if (1.0..2.0).contains(&t) { (t * 1000.0 * std::f32::consts::TAU).sin() * 0.0201 } else { 0.0 });
    let m = q.add_media(Media { id: 0, path: talk.to_string_lossy().into(), long: 4 * SEC, ..(**q.media.first().unwrap()).clone() });
    q.add_file(m, 0, None, None);
    let (a, b) = (q.sounds[0].id, q.sounds[1].id);
    q.track_mut(a).unwrap().duck = 0.8;
    q.track_mut(b).unwrap().speech = true;
    let v = all(&q, RATE * 4);
    let loud = |a: f32, b: f32| v[(a * RATE as f32) as usize * 2..(b * RATE as f32) as usize * 2].iter().fold(0f32, |m, x| m.max(x.abs()));
    assert!(loud(0.5, 0.9) > 0.38 && loud(1.5, 1.9) < 0.14 && loud(3.5, 3.9) > 0.36, "{} {} {}", loud(0.5, 0.9), loud(1.5, 1.9), loud(3.5, 3.9));
}
#[test]
fn it_never_goes_over_the_top() {
    let p = wav("l.wav", 2.0, |t| (t * 90.0 * std::f32::consts::TAU).sin() * 0.95);
    let (mut q, c) = project(&p, 2.0);
    q.clip_mut(c).unwrap().tone.gain = 12.0.into();
    assert!(all(&q, RATE * 2).iter().all(|x| x.abs() <= 1.0));
}
#[test]
fn effects_run_and_stay_in_bounds() {
    let p = wav("e.wav", 2.0, |t| (t * 180.0 * std::f32::consts::TAU).sin() * 0.3 + (t * 7919.0).sin() * 0.05);
    for d in fx::SOUND_EFFECTS {
        let (mut q, c) = project(&p, 2.0);
        q.clip_mut(c).unwrap().tone.fx.push(Fx::new(77, d.id));
        let t = std::time::Instant::now();
        let v = all(&q, RATE * 2);
        assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{}", d.id);
        assert!(v[RATE..].iter().any(|x| x.abs() > 1e-3) || d.id == "gate" || d.id == "denoise", "{} is silent", d.id);
        println!("{:10} {:.1} % of one core", d.id, t.elapsed().as_secs_f64() / 2.0 * 100.0);
        if d.id == "pitch" { let h = hz(&v[RATE / 2 * 2..RATE * 3 / 2 * 2]); assert!((h - 180.0 * 2f32.powf(5.0 / 12.0)).abs() < 40.0, "{h}"); }
    }
}
#[test]
fn it_hears_silence_and_beats() {
    let p = wav("s.wav", 6.0, |t| if (2.0..3.5).contains(&t) || t > 5.0 { 0.0005 } else { (t * 220.0 * std::f32::consts::TAU).sin() * 0.3 });
    let s = listen::silences(&p, 0, -40.0, 0.4, 0.1).unwrap();
    assert_eq!(s.len(), 2, "{s:?}");
    assert!((s[0].0 - 2.1).abs() < 0.05 && (s[0].1 - 3.4).abs() < 0.05, "{s:?}");
    // 132 beats a minute.
    let p = wav("beat.wav", 20.0, |t| { let u = t % (60.0 / 132.0); (u * 70.0 * std::f32::consts::TAU).sin() * (-u * 18.0).exp() * 0.8 + ((t * 9173.0).sin() * 43758.5).fract() * 0.02 });
    let (bpm, b) = listen::beats(&p, 0).unwrap();
    assert!((bpm - 132.0).abs() < 1.0, "{bpm}");
    let off = b[4..].iter().map(|x| { let u = x % (60.0 / 132.0); u.min(60.0 / 132.0 - u) }).fold(0.0, f64::max);
    assert!(off < 0.03 && (b.len() as i32 - 44).abs() <= 2, "{off} {}", b.len());
}
#[test]
fn every_made_sound_is_there() { for m in made::ALL { let x = made::make(m.id).unwrap(); assert!(x.len() > 500 && x.iter().all(|s| s.is_finite() && s.abs() <= 0.81), "{}", m.id); } let _ = STEP; }

#[test]
fn silence_has_no_fabricated_tempo() {
    let path=wav("silent-beats.wav",4.0, |_| 0.0);
    assert!(listen::beats(&path,0).is_none());
}
#[test]
fn relink_reopens_audio_decoder_with_same_media_id() {
    let a=wav("relink-a.wav",2.0,|t|(t*200.0*std::f32::consts::TAU).sin()*0.4);
    let b=wav("relink-b.wav",2.0,|t|(t*600.0*std::f32::consts::TAU).sin()*0.4);
    let (mut p,_)=project(&a,2.0);
    let mut mixer=Mixer::new(Arc::new(p.clone()));let mut first=vec![];mixer.stretch(0,&mut first,RATE);
    let id=p.media[0].id;p.media_mut(id).unwrap().path=b.to_string_lossy().into();
    mixer.project=Arc::new(p);mixer.jumped();let mut second=vec![];mixer.stretch(0,&mut second,RATE);
    assert!((hz(&first[RATE..])-200.0).abs()<5.0);assert!((hz(&second[RATE..])-600.0).abs()<5.0);
}
