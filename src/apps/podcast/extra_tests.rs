//! PODCAST, second round: the RNNoise engine (rate and frame adapters, delay, noise, voice, switching), the MP3 export
//! (a round trip through a decoder, the tags and chapters, progress, cancel) and the platter riding the focused fader.

use super::clean::*;
use super::dsp::*;
use super::mp3;
use super::params::*;
use super::ride::{self, Focus, Ride, Target};
use super::tests::{rig, tmp, SR};
use super::wide::Act;
use super::*;
use crate::platter::{Haptic, Reading};
use crate::ui_kit::pan::{platter_owner_with, Owner};
use std::f32::consts::TAU;

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn db(x: f32) -> f32 {
    lin_to_db(x)
}

fn white(amp: f32, n: usize, seed: u32) -> Vec<f32> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            amp * (((s >> 8) as f32 / 8_388_608.0) - 1.0)
        })
        .collect()
}

fn tone(rate: f32, f: f32, amp: f32, n: usize) -> Vec<f32> {
    (0..n).map(|i| amp * (TAU * f * i as f32 / rate).sin()).collect()
}

/// A voice-like signal: a pulse train at a gliding pitch through three formant resonators (an "ah"), with a 3.5 Hz
/// syllable envelope and gaps between the syllables. Normalised to `rms_db` while it speaks.
pub(super) fn voice(rate: f32, secs: f32, rms_db: f32) -> Vec<f32> {
    let n = (secs * rate) as usize;
    let mut ph = 0.0f32;
    let forms = [(730.0f32, 90.0f32, 1.0f32), (1090.0, 110.0, 0.5), (2440.0, 160.0, 0.25)];
    let mut st = [(0.0f32, 0.0f32); 3];
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / rate;
        let f0 = 110.0 + 25.0 * (TAU * 0.4 * t).sin();
        ph += f0 / rate;
        let pulse = if ph >= 1.0 {
            ph -= 1.0;
            1.0
        } else {
            0.0
        };
        let mut y = 0.0;
        for (k, (f, bw, g)) in forms.iter().enumerate() {
            let r = (-std::f32::consts::PI * bw / rate).exp();
            let a1 = 2.0 * r * (TAU * f / rate).cos();
            let a2 = -r * r;
            let v = pulse + a1 * st[k].0 + a2 * st[k].1;
            st[k] = (v, st[k].0);
            y += g * v * (1.0 - r);
        }
        let syl = (0.5 - 0.5 * (TAU * 3.5 * t).cos()).powf(0.7);
        out.push(y * syl);
    }
    let r = rms(&out).max(1e-9);
    let g = db_to_lin(rms_db) / r;
    out.iter().map(|v| v * g).collect()
}

fn run(c: &mut Cleaner, x: &[f32]) -> Vec<f32> {
    x.iter().map(|v| c.process(*v)).collect()
}

fn rnn_set(purify: f32) -> CleanSet {
    CleanSet { on: true, purify, derev: 0.0, deplo: 0.0, wet: 1.0, ab: false, engine: Engine::Rnn }
}

// ------------------------------------------------------------------------------------------------ the resampler

#[test]
fn the_resampler_keeps_a_tone_and_rejects_what_cannot_be_kept() {
    for (from, to) in [(44_100.0f32, 48_000.0f32), (48_000.0, 44_100.0), (96_000.0, 48_000.0), (48_000.0, 16_000.0)] {
        let mut r = Resampler::new(from as f64 / to as f64);
        let f = 1_000.0;
        let x = tone(from, f, 0.5, (from * 0.5) as usize);
        let mut y = Vec::new();
        for v in &x {
            r.push(*v);
            while r.ready() {
                y.push(r.next());
            }
        }
        // the output is the input at the new rate with no delay: compare with a sine at the new rate
        let want = tone(to, f, 0.5, y.len());
        let (a, b) = (to as usize / 10, y.len() - to as usize / 10);
        let err = rms(&y[a..b].iter().zip(&want[a..b]).map(|(p, q)| p - q).collect::<Vec<_>>());
        assert!(db(err / 0.35) < -60.0, "{from} -> {to}: error {} dB", db(err / 0.35));
    }
    // a tone above the new Nyquist is taken out, not folded back
    let mut r = Resampler::new(48_000.0 / 16_000.0);
    let x = tone(48_000.0, 11_000.0, 0.5, 24_000);
    let mut y = Vec::new();
    for v in &x {
        r.push(*v);
        while r.ready() {
            y.push(r.next());
        }
    }
    assert!(db(rms(&y[2000..]) / 0.35) < -40.0, "alias {} dB", db(rms(&y[2000..]) / 0.35));
}

// ------------------------------------------------------------------------------------------------ RNNoise: delay and frames

/// Impulse response of the rnn path with the network bypassed: where does a tone land against the dry path?
fn path_error_db(sr: f32) -> f32 {
    let mut c = Cleaner::new(sr);
    c.set_bypass_nn(true);
    c.apply(rnn_set(1.0));
    let n = (sr * 3.0) as usize;
    let x = tone(sr, 1_000.0, 0.3, n);
    let y = run(&mut c, &x);
    assert_eq!(c.rnn_underruns(), 0, "the output never ran dry at {sr}");
    // the same input through the classic engine with PURIFY at 0 (a transparent STFT; both go through the same de-plosive
    // split, whose phase is not the dry path's): equal timing means the two outputs are the same signal
    let mut k = Cleaner::new(sr);
    k.apply(CleanSet { on: true, purify: 0.0, derev: 0.0, deplo: 0.0, wet: 1.0, ab: false, engine: Engine::Classic });
    let z = run(&mut k, &x);
    let (a, b) = ((sr * 1.0) as usize, n);
    let err: Vec<f32> = (a..b).map(|i| y[i] - z[i]).collect();
    db(rms(&err) / rms(&x[a..b]))
}

#[test]
fn every_path_has_the_same_delay_at_every_rate() {
    assert_eq!(Cleaner::latency_at(48_000.0), LATENCY);
    assert_eq!(Cleaner::new(48_000.0).latency(), 960);
    for sr in [48_000.0f32, 44_100.0, 32_000.0, 96_000.0, 16_000.0, 22_050.0] {
        let e = path_error_db(sr);
        // 1 kHz, 0.3: a one-sample misalignment would show at about -17 dB at 48 kHz
        assert!(e < -40.0, "{sr} Hz: the paths are {e:.1} dB apart");
    }
}

#[test]
fn the_dry_the_classic_and_the_rnn_path_are_the_same_delay() {
    // an impulse through each of the three (the rnn one with the network bypassed): all land `latency` samples later
    for sr in [48_000.0f32, 44_100.0] {
        let lat = Cleaner::latency_at(sr);
        // classic, on
        let mut c = Cleaner::new(sr);
        c.apply(CleanSet { on: true, purify: 0.0, derev: 0.0, deplo: 0.0, wet: 1.0, ab: false, engine: Engine::Classic });
        let mut x = vec![0.0; (sr * 0.5) as usize];
        x[2000] = 1.0;
        let y = run(&mut c, &x);
        let at = y.iter().cloned().enumerate().max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap()).unwrap().0;
        assert_eq!(at, 2000 + lat, "classic at {sr}");
        // off: the same
        let mut c = Cleaner::new(sr);
        let y = run(&mut c, &x);
        let at = y.iter().cloned().enumerate().max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap()).unwrap().0;
        assert_eq!(at, 2000 + lat, "off at {sr}");
        // rnn, network bypassed, after its warm-up
        let mut c = Cleaner::new(sr);
        c.set_bypass_nn(true);
        c.apply(rnn_set(1.0));
        let mut x = vec![0.0; (sr * 1.0) as usize];
        x[(sr * 0.5) as usize] = 1.0;
        let y = run(&mut c, &x);
        let i0 = (sr * 0.5) as usize + lat;
        let at = (i0 - 3..i0 + 3).max_by(|a, b| y[*a].abs().partial_cmp(&y[*b].abs()).unwrap()).unwrap();
        assert_eq!(at, i0, "rnn at {sr}");
    }
}

#[test]
fn the_first_frame_and_the_first_use_are_not_audible() {
    // switching the cleanup on with RNNoise: nothing but the delayed dry signal for the warm-up, then the cross-in
    let mut c = Cleaner::new(SR);
    c.apply(rnn_set(1.0));
    let x = tone(SR, 300.0, 0.3, 48_000);
    let t0 = std::time::Instant::now();
    let y = run(&mut c, &x);
    eprintln!("podcast: one second through a cold RNNoise path incl. its first frame: {:?}", t0.elapsed());
    for i in 1000..4000 {
        assert!((y[i] - x[i - LATENCY]).abs() < 1e-3, "dry during the warm-up at {i}");
    }
    let step = y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(step < 0.05, "largest step {step}");
}

// ------------------------------------------------------------------------------------------------ RNNoise: what it does

/// Noise of a colour: 0 white, otherwise one-pole low-passed (`lp`: the coefficient) and set to `noise_db` rms.
fn noise_of(colour: f32, noise_db: f32, n: usize, seed: u32) -> Vec<f32> {
    let raw = white(1.732, n, seed);
    let mut y = 0.0f32;
    let mut nz: Vec<f32> = if colour <= 0.0 { raw } else { raw.iter().map(|v| { y += (v - y) * colour; y }).collect() };
    let g = db_to_lin(noise_db) / rms(&nz);
    for v in nz.iter_mut() {
        *v *= g;
    }
    nz
}

fn voice_in_colour(colour: f32, noise_db: f32) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    // 2 s of noise, then 4 s of voice over the same noise
    let n = (SR * 6.0) as usize;
    let mut v = vec![0.0; (SR * 2.0) as usize];
    v.extend(voice(SR, 4.0, -22.0));
    let nz = noise_of(colour, noise_db, n, 7);
    let mix: Vec<f32> = v.iter().zip(&nz).map(|(a, b)| a + b).collect();
    (v, nz, mix)
}

#[test]
fn rnnoise_takes_the_noise_down_and_keeps_the_voice() {
    // a fan-like (low-passed) noise, 2 s alone and then under a voice-like signal
    let (clean, _nz, mix) = voice_in_colour(0.25, -34.0);
    let mut c = Cleaner::new(SR);
    c.apply(rnn_set(1.0));
    let y = run(&mut c, &mix);
    let lat = c.latency();
    let (a, b) = (SR as usize, 2 * SR as usize - lat);
    let before = db(rms(&mix[a..b]));
    let after = db(rms(&y[a + lat..b + lat]));
    eprintln!("podcast: RNNoise, fan-like noise only: {before:.1} dBFS -> {after:.1} dBFS ({:.1} dB down)", before - after);
    assert!(before - after > 20.0, "noise only dropped {:.1} dB", before - after);
    // the voice keeps its level (the output against the clean voice, the best alignment within a few samples)
    let (a, b) = (3 * SR as usize, 6 * SR as usize - lat - 8);
    let kept = db(rms(&y[a + lat..b + lat]) / rms(&clean[a..b]));
    eprintln!("podcast: RNNoise, voice over fan-like noise: level kept {kept:+.1} dB");
    assert!(kept > -2.0 && kept < 1.0, "the voice's level changed by {kept:.1} dB");
    // and the output follows the voice: its correlation with the clean voice (a few samples either way) is high
    let best = (lat as i64 - 12..=lat as i64 + 4)
        .map(|d| {
            let (mut xy, mut xx, mut yy) = (0.0f64, 0.0f64, 0.0f64);
            for i in a..b {
                let (p, q) = (y[(i as i64 + d) as usize] as f64, clean[i] as f64);
                xy += p * q;
                xx += p * p;
                yy += q * q;
            }
            xy / (xx * yy).sqrt()
        })
        .fold(0.0f64, f64::max);
    eprintln!("podcast: RNNoise, voice over fan-like noise: correlation with the clean voice {best:.2}");
    assert!(best > 0.8, "correlation {best:.2}");
    // white noise is not what the network learned to take away: it goes down, but far less (documented, not hidden)
    let (_, _, wmix) = voice_in_colour(0.0, -34.0);
    let mut c = Cleaner::new(SR);
    c.apply(rnn_set(1.0));
    let yw = run(&mut c, &wmix);
    let drop = db(rms(&wmix[SR as usize..2 * SR as usize - lat])) - db(rms(&yw[SR as usize + lat..2 * SR as usize]));
    eprintln!("podcast: RNNoise, white noise only: {drop:.1} dB down");
    assert!(drop > 3.0, "white noise dropped {drop:.1} dB");
}

fn voice_in_white(noise_db: f32) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    voice_in_colour(0.0, noise_db)
}

#[test]
fn rnnoise_strength_is_how_much_of_the_network_you_hear() {
    let (_, _, mix) = voice_in_white(-34.0);
    let level = |p: f32| {
        let mut c = Cleaner::new(SR);
        c.apply(rnn_set(p));
        let y = run(&mut c, &mix);
        let lat = c.latency();
        db(rms(&y[SR as usize + lat..2 * SR as usize]))
    };
    let (l0, l5, l1) = (level(0.0), level(0.5), level(1.0));
    eprintln!("podcast: RNNoise strength 0 / 0.5 / 1 on noise: {l0:.1} / {l5:.1} / {l1:.1} dBFS");
    let dry = db(rms(&mix[SR as usize..2 * SR as usize]));
    assert!((l0 - dry).abs() < 0.5, "strength 0 is the original: {l0} vs {dry}");
    assert!(l5 < l0 - 3.0 && l1 < l5 - 2.0, "{l0} {l5} {l1}");
}

#[test]
fn compare_and_dry_wet_work_with_rnnoise() {
    let (_, _, mix) = voice_in_white(-34.0);
    let lat = Cleaner::latency_at(SR);
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { ab: true, ..rnn_set(1.0) });
    let y = run(&mut c, &mix);
    for i in 2 * SR as usize..3 * SR as usize {
        assert!((y[i] - mix[i - lat]).abs() < 1e-3, "A/B is the original at the same delay");
    }
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { wet: 0.0, ..rnn_set(1.0) });
    let y = run(&mut c, &mix);
    for i in 2 * SR as usize..3 * SR as usize {
        assert!((y[i] - mix[i - lat]).abs() < 1e-3, "dry/wet 0 is the original");
    }
    // half wet is between
    let at = |w: f32| {
        let mut c = Cleaner::new(SR);
        c.apply(CleanSet { wet: w, ..rnn_set(1.0) });
        let y = run(&mut c, &mix);
        db(rms(&y[SR as usize + lat..2 * SR as usize]))
    };
    let (w0, w5, w1) = (at(0.0), at(0.5), at(1.0));
    assert!(w1 < w5 && w5 < w0, "{w0} {w5} {w1}");
}

#[test]
fn de_plosive_and_de_reverb_work_in_front_of_and_behind_rnnoise() {
    // the network is bypassed so the two stages are measured on their own
    // a plosive: 70 Hz burst of 40 ms over a quiet 200 Hz voice
    let n = SR as usize * 4;
    let mut x = tone(SR, 200.0, 0.05, n);
    for i in 0..(0.04 * SR) as usize {
        let t = i as f32 / SR;
        x[(2.0 * SR) as usize + i] += 0.5 * (TAU * 70.0 * t).sin() * (std::f32::consts::PI * t / 0.04).sin();
    }
    let burst = |amount: f32| {
        let mut c = Cleaner::new(SR);
        c.set_bypass_nn(true);
        c.apply(CleanSet { deplo: amount, ..rnn_set(1.0) });
        let y = run(&mut c, &x);
        let lat = c.latency();
        let s = (2.0 * SR) as usize + lat;
        rms(&y[s..s + (0.04 * SR) as usize])
    };
    let (off, on) = (burst(0.0), burst(1.0));
    assert!(db(on / off) < -4.0, "de-plosive takes the burst down {:.1} dB", db(on / off));
    // reverb: 100 ms of noise, then its tail dying away over 0.6 s (60 dB)
    let mut x = white(0.3, SR as usize / 10, 3);
    let tail = white(1.0, SR as usize / 2, 4);
    for (i, t) in tail.iter().enumerate() {
        x.push(t * 0.3 * db_to_lin(-60.0 * i as f32 / (0.6 * SR)) * db_to_lin(-6.0));
    }
    x.extend(vec![0.0; SR as usize / 2]);
    let tail_level = |amount: f32| {
        let mut c = Cleaner::new(SR);
        c.set_bypass_nn(true);
        c.apply(CleanSet { derev: amount, ..rnn_set(1.0) });
        let mut pre = white(0.02, SR as usize, 9);
        pre.extend(&x);
        let y = run(&mut c, &pre);
        let lat = c.latency();
        let s = SR as usize + lat;
        (rms(&y[s..s + 3000]), rms(&y[s + 6000..s + 9000]))
    };
    let (b0, t0) = tail_level(0.0);
    let (b1, t1) = tail_level(1.0);
    eprintln!("podcast: RNNoise path de-reverb: burst {:+.1} dB, tail {:+.1} dB", db(b1 / b0), db(t1 / t0));
    // a steady sound looks a little like a tail to a one-band model (the same in the classic engine), so the direct sound
    // is allowed to give up to 4 dB; what matters is that the dying tail goes down clearly more than the burst does
    assert!(db(b1 / b0) > -4.0, "the direct sound stays: {:.1} dB", db(b1 / b0));
    assert!(db(t1 / t0) - db(b1 / b0) < -2.0, "the tail goes down more than the burst: tail {:.1} dB, burst {:.1} dB", db(t1 / t0), db(b1 / b0));
}

// ------------------------------------------------------------------------------------------------ switching

#[test]
fn switching_engine_cleanup_and_compare_never_clicks() {
    let (_, _, mix) = voice_in_white(-40.0);
    let x: Vec<f32> = mix.iter().zip(tone(SR, 300.0, 0.25, mix.len())).map(|(a, b)| a + b).collect();
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { on: true, purify: 0.7, derev: 0.3, deplo: 0.3, wet: 1.0, ab: false, engine: Engine::Classic });
    let mut y = Vec::new();
    let mut marks = Vec::new();
    for (i, v) in x.iter().enumerate() {
        // every 0.37 s something flips: engine, cleanup, compare, in turn
        if i % 17_760 == 0 && i > 0 {
            let k = (i / 17_760) % 4;
            let mut s = CleanSet { on: true, purify: 0.7, derev: 0.3, deplo: 0.3, wet: 1.0, ab: false, engine: c_engine(&c) };
            match k {
                0 => s.engine = if s.engine == Engine::Rnn { Engine::Classic } else { Engine::Rnn },
                1 => s.ab = true,
                2 => s.on = false,
                _ => {}
            }
            marks.push(i);
            c.apply(s);
        }
        y.push(c.process(*v));
    }
    assert!(y.iter().all(|v| v.is_finite()));
    // a click is a step much larger than the signal's own largest slope; the 300 Hz tone at 0.25 moves at most 0.0098 a sample
    let steps: Vec<f32> = y.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    let worst = steps.iter().cloned().fold(0.0f32, f32::max);
    let own = x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    eprintln!("podcast: switching: largest step {worst:.4} (the input's own {own:.4}), {} switches", marks.len());
    assert!(worst < own * 1.6 + 0.01, "a step of {worst}");
}

fn c_engine(c: &Cleaner) -> Engine {
    c.selected_engine()
}

#[test]
fn the_engine_choice_is_a_saved_control() {
    let mut r = rig();
    r.a.sh.set(cp(2, C_ENGINE), 1.0);
    assert_eq!(r.a.sh.strip_set(2).clean.engine, Engine::Rnn);
    assert_eq!(r.a.sh.strip_set(1).clean.engine, Engine::Classic);
    let saved = r.a.instance_params();
    let p = saved.iter().find(|p| p.label == "MIC 3 Engine").expect("saved");
    assert_eq!(p.value, "RNNOISE");
    let mut r2 = rig();
    r2.a.restore_params(&saved);
    assert_eq!(r2.a.sh.pick(cp(2, C_ENGINE)), 1);
    assert_eq!(r2.a.sh.pick(cp(1, C_ENGINE)), 0);
}

#[test]
fn the_cleanup_panel_names_both_engines_and_says_what_rnnoise_is() {
    let mut r = rig();
    r.a.sel_ch = 0;
    let ws = r.a.wide_ws();
    let labels: Vec<String> = ws.iter().filter_map(|w| if let crate::ui_kit::wide_kit::Kind::Btn { label, .. } = &w.kind { Some(label.clone()) } else { None }).collect();
    assert!(labels.contains(&"CLASSIC (SPECTRAL)".to_string()) && labels.contains(&"RNNOISE (LEARNED)".to_string()), "{labels:?}");
    let text = |ws: &[crate::ui_kit::wide_kit::Wd<Act>]| -> String { ws.iter().filter_map(|w| if let crate::ui_kit::wide_kit::Kind::Text { s, .. } = &w.kind { Some(s.clone()) } else { None }).collect::<Vec<_>>().join(" | ") };
    assert!(text(&ws).contains("NOT A NEURAL NETWORK") && text(&ws).contains("NOTHING LEAVES IT"));
    r.a.sh.set(cp(0, C_ENGINE), 1.0);
    let t = text(&r.a.wide_ws());
    assert!(t.contains("SMALL NEURAL NETWORK TRAINED ON SPEECH AND NOISE") && t.contains("NOTHING LEAVES IT") && t.contains("MUSIC"), "{t}");
    // a tap on the button picks the engine
    let b = r.a.wide_ws().into_iter().find(|w| w.act == Some(Act::Choice(cp(0, C_ENGINE), 0))).unwrap();
    let view = 4.0 * 720.0 - 48.0;
    let (cx, cy) = b.r.center();
    r.a.pointer_wide(cx - view, cy, view);
    r.a.pointer_wide(-1.0, -1.0, view);
    assert_eq!(r.a.sh.pick(cp(0, C_ENGINE)), 0);
}

fn thread_cpu_secs() -> f64 {
    unsafe {
        let mut t: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t);
        t.tv_sec as f64 + t.tv_nsec as f64 * 1e-9
    }
}

#[test]
fn what_rnnoise_costs() {
    // one channel, per engine, at 48 kHz and at 44.1 kHz (with the resamplers)
    for (sr, engine) in [(48_000.0f32, Engine::Classic), (48_000.0, Engine::Rnn), (44_100.0, Engine::Rnn)] {
        let mut c = Cleaner::new(sr);
        c.apply(CleanSet { on: true, purify: 0.7, derev: 0.5, deplo: 0.5, wet: 1.0, ab: false, engine });
        let x = white(0.1, (sr * 6.0) as usize, 1);
        let _ = run(&mut c, &x[..(sr * 1.0) as usize]);
        let t0 = thread_cpu_secs();
        let mut s = 0.0;
        for v in &x[(sr * 1.0) as usize..] {
            s += c.process(*v);
        }
        let per = (thread_cpu_secs() - t0) / 5.0;
        eprintln!("podcast: one channel of cleanup, {engine:?} at {sr} Hz: {:.2}% of one core of this machine ({s:.1})", per * 100.0);
        assert!(per < 0.08);
    }
    // all seven strips, RNNoise on every one, recording, pads playing
    let mut r = rig();
    for ch in 0..N_CH {
        r.a.sh.apply_preset(ch, if ch == CH_CALL { 4 } else { 1 });
        r.a.sh.set(cp(ch, C_CLEAN), 1.0);
        r.a.sh.set(cp(ch, C_ENGINE), 1.0);
        r.a.sh.set(cp(ch, C_DEREV), 0.5);
        r.a.sh.set(cp(ch, C_DEPLO), 0.5);
        r.a.sh.set(cp(ch, C_PURIFY), 0.7);
    }
    r.a.start_take();
    for ch in 0..N_SRC {
        *r.a.sh.inputs[ch].lock().unwrap() = Some(Arc::new(Mutex::new(white(0.1, 128, ch as u32 + 1))));
    }
    r.a.sh.pad_press(24);
    let _ = r.run_with(|_| {}, 600); // the warm-up and the first frames
    let secs = 10.0;
    let blocks = (secs * SR / 128.0) as usize;
    let t0 = thread_cpu_secs();
    let _ = r.run_with(|_| {}, blocks);
    let cost = (thread_cpu_secs() - t0) / secs as f64;
    r.a.stop_take();
    eprintln!("podcast: all seven strips with RNNoise, de-reverb, de-plosive, pads and recording: {:.2}% of one core of this machine", cost * 100.0);
    assert!(cost < 0.5, "{:.1}% of a core", cost * 100.0);
}

// ------------------------------------------------------------------------------------------------ MP3

pub(super) fn decode(path: &Path) -> (Vec<Vec<f32>>, u32) {
    use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, errors::Error, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    let file = std::fs::File::open(path).unwrap();
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let probed = symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(file), Default::default()), &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default()).unwrap();
    let mut format = probed.format;
    let track = format.default_track().unwrap();
    let id = track.id;
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).unwrap();
    let mut chans: Vec<Vec<f32>> = Vec::new();
    let mut rate = 0;
    loop {
        let p = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(_)) => break,
            Err(e) => panic!("{e}"),
        };
        if p.track_id() != id {
            continue;
        }
        let d = dec.decode(&p).unwrap();
        let spec = *d.spec();
        rate = spec.rate;
        let n = spec.channels.count();
        if chans.is_empty() {
            chans = vec![Vec::new(); n];
        }
        let mut sb = SampleBuffer::<f32>::new(d.capacity() as u64, spec);
        sb.copy_interleaved_ref(d);
        for f in sb.samples().chunks_exact(n) {
            for (c, v) in f.iter().enumerate() {
                chans[c].push(*v);
            }
        }
    }
    (chans, rate)
}

pub(super) fn write_wav(path: &Path, rate: u32, chans: &[Vec<f32>]) {
    let spec = hound::WavSpec { channels: chans.len() as u16, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..chans[0].len() {
        for c in chans {
            w.write_sample((c[i].clamp(-1.0, 1.0) * 8_388_607.0).round() as i32).unwrap();
        }
    }
    w.finalize().unwrap();
}

pub(super) fn goertzel(x: &[f32], rate: f32, f: f32) -> f32 {
    let w = TAU * f / rate;
    let (mut c, mut s) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        c += *v as f64 * (w * i as f32).cos() as f64;
        s += *v as f64 * (w * i as f32).sin() as f64;
    }
    (2.0 * (c * c + s * s).sqrt() / x.len() as f64) as f32
}

fn lufs(l: &[f32], r: &[f32], rate: u32) -> f32 {
    let mut m = Measurer::new(rate as f32);
    for i in 0..l.len() {
        m.push(l[i], r[i]);
    }
    m.finish().integrated
}

#[test]
fn a_known_sine_survives_every_rate_with_its_length_and_loudness() {
    let dir = tmp("mp3-sine");
    let n = 48_000 * 4;
    let l = tone(SR, 1_000.0, 0.25, n);
    let r = tone(SR, 1_000.0, 0.25, n);
    let wav = dir.join("sine.wav");
    write_wav(&wav, 48_000, &[l.clone(), r.clone()]);
    let want_lufs = lufs(&l, &r, 48_000);
    for (i, q) in [mp3::Quality::Cbr(128), mp3::Quality::Cbr(192), mp3::Quality::Cbr(256), mp3::Quality::Cbr(320), mp3::Quality::Vbr].into_iter().enumerate() {
        let out = dir.join(format!("sine{i}.mp3"));
        let prog = mp3::Progress::default();
        let e = mp3::encode_wav(&wav, &out, q, &mp3::Tags { show: "S".into(), title: "T".into(), ..Default::default() }, &[], &prog).unwrap();
        let (ch, rate) = decode(&out);
        assert_eq!(rate, 48_000);
        assert_eq!(ch.len(), 2);
        // length: the decoder trims the encoder delay and the padding from the Info tag, so it is the input's, to a frame
        let diff = ch[0].len() as i64 - n as i64;
        assert!(diff.abs() <= 1152, "{q:?}: {} frames for {n} ({diff:+})", ch[0].len());
        // loudness (BS.1770, gated) within 0.3 LU
        let got = lufs(&ch[0], &ch[1], rate);
        assert!((got - want_lufs).abs() < 0.3, "{q:?}: {got:.2} LUFS vs {want_lufs:.2}");
        // the 1 kHz is where it should be, everything else is under -35 dB
        let mid = &ch[0][4000..ch[0].len() - 4000];
        let a = goertzel(mid, 48_000.0, 1_000.0);
        assert!((a - 0.25).abs() < 0.02, "{q:?}: amplitude {a}");
        let resid = rms(&mid.iter().enumerate().map(|(k, v)| v - a * (TAU * 1_000.0 * (k + 4000) as f32 / SR + 0.0).sin()).collect::<Vec<_>>());
        let _ = resid;
        let total = rms(mid);
        let tone_rms = a / 2f32.sqrt();
        let other = (total * total - tone_rms * tone_rms).max(0.0).sqrt();
        assert!(db(other / tone_rms) < -35.0, "{q:?}: everything else at {:.1} dB", db(other / tone_rms));
        // the size is the bitrate
        let kbps = e.bytes as f32 * 8.0 / 4.0 / 1000.0;
        match q {
            mp3::Quality::Cbr(k) => assert!((kbps - k as f32).abs() < k as f32 * 0.04, "{q:?}: {kbps:.0} kbps"),
            mp3::Quality::Vbr => assert!(kbps > 60.0 && kbps < 330.0, "vbr {kbps:.0} kbps"),
        }
        eprintln!("podcast: mp3 {q:?}: {} frames ({diff:+}), {got:.2} LUFS (in {want_lufs:.2}), tone {a:.3}, other {:.1} dB, {kbps:.0} kbps", ch[0].len(), db(other / tone_rms));
    }
}

#[test]
fn a_mono_stem_and_an_odd_rate_encode_too() {
    let dir = tmp("mp3-mono");
    // a mono 44.1 kHz stem
    let x = tone(44_100.0, 440.0, 0.3, 44_100 * 2);
    write_wav(&dir.join("m.wav"), 44_100, &[x.clone()]);
    let prog = mp3::Progress::default();
    mp3::encode_wav(&dir.join("m.wav"), &dir.join("m.mp3"), mp3::Quality::Cbr(128), &mp3::Tags::default(), &[], &prog).unwrap();
    let (ch, rate) = decode(&dir.join("m.mp3"));
    assert_eq!((ch.len(), rate), (1, 44_100));
    assert!((ch[0].len() as i64 - x.len() as i64).abs() <= 1152);
    // a 96 kHz master is converted to 48 kHz, same duration
    let y = tone(96_000.0, 1_000.0, 0.25, 96_000 * 2);
    write_wav(&dir.join("h.wav"), 96_000, &[y.clone(), y]);
    mp3::encode_wav(&dir.join("h.wav"), &dir.join("h.mp3"), mp3::Quality::Cbr(192), &mp3::Tags::default(), &[], &prog).unwrap();
    let (ch, rate) = decode(&dir.join("h.mp3"));
    assert_eq!((ch.len(), rate), (2, 48_000));
    assert!((ch[0].len() as i64 - 96_000).abs() <= 2 * 1152, "{}", ch[0].len());
    let a = goertzel(&ch[0][4000..ch[0].len() - 4000], 48_000.0, 1_000.0);
    assert!((a - 0.25).abs() < 0.03, "{a}");
}

#[test]
fn the_tags_and_the_chapters_are_in_the_file() {
    let dir = tmp("mp3-tags");
    let x = tone(SR, 500.0, 0.2, 48_000 * 10);
    write_wav(&dir.join("t.wav"), 48_000, &[x.clone(), x]);
    let chapters = mp3::chapters_from(&[(2.0, "Guest".to_string()), (6.5, String::new())], 10.0);
    assert_eq!(chapters.len(), 3, "an Intro is added when the first marker is later than half a second");
    assert_eq!((chapters[0].start_ms, chapters[0].end_ms, chapters[0].title.as_str()), (0, 2000, "Intro"));
    assert_eq!((chapters[1].start_ms, chapters[1].end_ms), (2000, 6500));
    assert_eq!((chapters[2].start_ms, chapters[2].end_ms, chapters[2].title.as_str()), (6500, 10_000, "Chapter 2"));
    let tags = mp3::Tags { show: "THE SHOW".into(), title: "EPISODE ÅÄÖ 12".into(), track: Some(7), date: "2026-11-28".into(), comment: "hello".into() };
    mp3::encode_wav(&dir.join("t.wav"), &dir.join("t.mp3"), mp3::Quality::Cbr(192), &tags, &chapters, &mp3::Progress::default()).unwrap();
    let bytes = std::fs::read(dir.join("t.mp3")).unwrap();
    let id = mp3::read_id3(&bytes).expect("an ID3 tag first in the file");
    assert_eq!(id.version, 4);
    assert_eq!((id.title.as_str(), id.artist.as_str(), id.album.as_str(), id.track.as_str(), id.date.as_str(), id.genre.as_str()), ("EPISODE ÅÄÖ 12", "THE SHOW", "THE SHOW", "7", "2026-11-28", "Podcast"));
    assert_eq!(id.comment, "hello");
    assert!(id.encoder.contains("rusty_mp3"));
    assert_eq!(id.chapters, chapters);
    assert_eq!(id.toc, vec!["chp0", "chp1", "chp2"]);
    assert!(id.toc_top_level);
    // the audio follows the tag at once, and starts with a frame sync (the Info frame)
    assert_eq!(bytes[id.size], 0xFF);
    assert_eq!(bytes[id.size + 1] & 0xE0, 0xE0);
    // the Info frame holds the real frame count (the encoder wrote the final one over the placeholder)
    let info = &bytes[id.size..id.size + 600];
    assert!(info.windows(4).any(|w| w == b"Info" || w == b"Xing"), "the LAME-style Info frame");
    // ID3v2.4 sizes are syncsafe: no byte of the size has its top bit set
    assert!(bytes[6..10].iter().all(|b| b & 0x80 == 0));
}

#[test]
fn an_export_of_a_take_writes_the_masters_and_the_stems_and_leaves_the_wavs_alone() {
    let mut r = rig();
    r.a.show_name = "demo".to_string();
    r.a.sh.apply_preset(0, 0);
    let x = tone(SR, 700.0, 0.2, 48_000 * 3);
    r.a.sh.src[0].store(0, Relaxed);
    r.a.start_take();
    let _ = r.feed(0, &x[..48_000]);
    r.a.mark();
    let _ = r.feed(0, &x[48_000..96_000]);
    r.a.mark();
    let _ = r.feed(0, &x[96_000..]);
    r.a.stop_take();
    let dir = r.a.last.as_ref().unwrap().dir.clone();
    // a final master too
    r.a.run_master();
    for _ in 0..400 {
        if !r.a.busy_for_test() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    r.a.poll_job_for_test();
    let before: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|e| e == "wav").unwrap_or(false)).map(|p| (p.clone(), std::fs::read(&p).unwrap())).collect();
    assert!(before.len() >= 3, "master, master-final, a stem and the pads: {}", before.len());
    r.a.episode = "PILOT".to_string();
    r.a.sh.set(G_MP3_RATE, 1.0);
    r.a.sh.set(G_MP3_STEMS, 1.0);
    r.a.export_mp3();
    assert!(r.a.mp3_busy.load(Relaxed) || r.a.status.contains("MP3"));
    // the bar moves while it works (it is on another thread), and the audio thread is not held up meanwhile
    let mut last = 0.0f32;
    let mut saw_partial = false;
    for _ in 0..800 {
        let f = r.a.mp3_prog.fraction();
        assert!(f + 1e-6 >= last, "progress went back: {last} -> {f}");
        if f > 0.0 && f < 1.0 {
            saw_partial = true;
        }
        last = f;
        let _ = r.silence(1);
        r.a.tick(&Input::default());
        if !r.a.mp3_busy.load(Relaxed) {
            break;
        }
    }
    for _ in 0..200 {
        if !r.a.mp3_busy.load(Relaxed) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    r.a.tick(&Input::default());
    assert!(!r.a.mp3_busy.load(Relaxed));
    assert!(r.a.status.starts_with("MP3 DONE"), "{}", r.a.status);
    eprintln!("podcast: export saw the bar part way: {saw_partial}; {}", r.a.status);
    assert!((r.a.mp3_prog.fraction() - 1.0).abs() < 0.01);
    // every WAV is byte for byte as it was
    for (p, b) in &before {
        assert_eq!(&std::fs::read(p).unwrap(), b, "{} changed", p.display());
        let m = p.with_extension("mp3");
        assert!(m.is_file(), "{} is missing", m.display());
    }
    // the master: stereo, the take's length, the show and episode in the tag, the chapters from the two marks
    let bytes = std::fs::read(dir.join("master.mp3")).unwrap();
    let id = mp3::read_id3(&bytes).unwrap();
    assert_eq!((id.album.as_str(), id.title.as_str()), ("demo", "PILOT"));
    assert_eq!(id.chapters.len(), 3, "{:?}", id.chapters);
    assert_eq!(id.chapters[0].title, "Intro");
    let (ch, rate) = decode(&dir.join("master.mp3"));
    assert_eq!((ch.len(), rate), (2, 48_000));
    let wav_frames = hound::WavReader::open(dir.join("master.wav")).unwrap().duration() as i64;
    assert!((ch[0].len() as i64 - wav_frames).abs() <= 1152);
    assert_eq!(id.chapters.last().unwrap().end_ms as i64, (wav_frames as f64 / 48.0).round() as i64);
    // a stem is mono with its own title
    let stem = before.iter().map(|(p, _)| p.with_extension("mp3")).find(|p| p.file_stem().map(|s| !s.to_string_lossy().starts_with("master") && !s.to_string_lossy().starts_with("pads")).unwrap_or(false)).expect("a stem");
    let sid = mp3::read_id3(&std::fs::read(&stem).unwrap()).unwrap();
    assert!(sid.title.starts_with("PILOT - "), "{}", sid.title);
    assert_eq!(decode(&stem).0.len(), 1);
    // without stems: only the masters
    for f in std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()) {
        if f.path().extension().map(|e| e == "mp3").unwrap_or(false) {
            std::fs::remove_file(f.path()).unwrap();
        }
    }
    r.a.sh.set(G_MP3_STEMS, 0.0);
    r.a.export_mp3();
    for _ in 0..600 {
        if !r.a.mp3_busy.load(Relaxed) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let n = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().extension().map(|e| e == "mp3").unwrap_or(false)).count();
    assert_eq!(n, 2, "master and master-final");
}

#[test]
fn an_export_can_be_cancelled_and_leaves_no_half_file() {
    let dir = tmp("mp3-cancel");
    let x = tone(SR, 700.0, 0.2, 48_000 * 30);
    write_wav(&dir.join("master.wav"), 48_000, &[x.clone(), x]);
    let prog = std::sync::Arc::new(mp3::Progress::default());
    let p2 = std::sync::Arc::clone(&prog);
    let d2 = dir.clone();
    let h = std::thread::spawn(move || mp3::export_take(&d2, mp3::Quality::Cbr(320), false, "s", "e", None, &p2));
    for _ in 0..2000 {
        if prog.fraction() > 0.02 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    prog.cancel.store(true, Relaxed);
    let r = h.join().unwrap();
    assert_eq!(r.err().as_deref(), Some("CANCELLED"));
    assert!(!dir.join("master.mp3").exists());
    assert!(dir.join("master.wav").exists());
}

#[test]
fn the_mp3_controls_are_on_the_show_panel() {
    let mut r = rig();
    let ws = r.a.wide_ws();
    let labels: Vec<String> = ws.iter().filter_map(|w| if let crate::ui_kit::wide_kit::Kind::Btn { label, .. } = &w.kind { Some(label.clone()) } else { None }).collect();
    for want in ["EXPORT MP3", "128 K", "192 K", "256 K", "320 K", "VBR", "WITH STEMS"] {
        assert!(labels.contains(&want.to_string()), "{want} is not on SHOW: {labels:?}");
    }
    // the two name buttons show what the tags will carry
    for (act, start) in [(Act::NameShow, "SHOW"), (Act::NameEpisode, "EP")] {
        let w = ws.iter().find(|w| w.act == Some(act)).unwrap_or_else(|| panic!("{act:?} is not on SHOW"));
        let crate::ui_kit::wide_kit::Kind::Btn { label, .. } = &w.kind else { panic!("a button") };
        assert!(label.starts_with(start), "{label}");
    }
    // choosing a rate, then names with the keyboard
    let b = r.a.wide_ws().into_iter().find(|w| w.act == Some(Act::Choice(G_MP3_RATE, 3))).unwrap();
    let view = 5.0 * 720.0 - 48.0;
    let (cx, cy) = b.r.center();
    r.a.pointer_wide(cx - view, cy, view);
    r.a.pointer_wide(-1.0, -1.0, view);
    assert_eq!(r.a.sh.pick(G_MP3_RATE), 3);
    r.a.do_act(Act::NameEpisode);
    for c in "EP 12".chars() {
        if c == ' ' {
            r.a.do_act(Act::KeySpace);
        } else {
            r.a.do_act(Act::Key(c));
        }
    }
    r.a.do_act(Act::KeyDone);
    assert_eq!(r.a.episode, "EP 12");
    r.a.do_act(Act::NameShow);
    for _ in 0..40 {
        r.a.do_act(Act::Key('X'));
    }
    r.a.do_act(Act::KeyDone);
    assert_eq!(r.a.show_name.chars().count(), TITLE_MAX, "a show name may be 24 characters");
    let saved = r.a.instance_params();
    assert!(saved.iter().any(|p| p.label == "Episode Title" && p.value == "EP 12"));
    let mut r2 = rig();
    r2.a.restore_params(&saved);
    assert_eq!(r2.a.episode, "EP 12");
    assert_eq!(r2.a.show_name.chars().count(), TITLE_MAX);
    // no take: it says so
    let mut r3 = rig();
    r3.a.export_mp3();
    assert!(r3.a.status.contains("RECORD A TAKE FIRST"));
}

// ------------------------------------------------------------------------------------------------ the platter

fn reading(angle: f64, touched: bool) -> Reading {
    Reading { angle, velocity: 0.0, touched, present: true, stamp_us: 0 }
}

fn pin(angle: f64, touched: bool, fine: bool) -> Input {
    let mut i = Input::default();
    i.platter = reading(angle, touched);
    i.shoulders[0] = fine;
    i
}

/// Turns the platter from `from` by `turns` over `ticks` frames, then lets the value settle.
fn turn(a: &mut PodcastApp, from: f64, turns: f64, fine: bool) -> f64 {
    let ticks = 12;
    // a hand that was not on the platter, then put on it at `from`
    a.tick(&pin(from, false, fine));
    for k in 0..=ticks {
        a.tick(&pin(from + turns * std::f64::consts::TAU * k as f64 / ticks as f64, true, fine));
    }
    let end = from + turns * std::f64::consts::TAU;
    for _ in 0..40 {
        a.tick(&pin(end, true, fine));
    }
    // and taken off again (a release inside the 0 dB detent would snap there)
    a.tick(&pin(end, false, fine));
    end
}

#[test]
fn platter_steps_are_db_at_the_fader_speed_and_l1_is_five_times_finer() {
    // 60 dB x 0.35 = 21 dB a turn
    assert!((Ride::delta(std::f64::consts::FRAC_PI_2, ride::DB_PER_TURN_FULL * 0.35, false) - 5.25).abs() < 1e-4);
    assert!((Ride::delta(std::f64::consts::FRAC_PI_2, ride::DB_PER_TURN_FULL * 0.35, true) - 1.05).abs() < 1e-4);
    assert!((Ride::delta(-std::f64::consts::PI, ride::DB_PER_TURN_FULL * 0.35, false) + 10.5).abs() < 1e-4);
    let mut r = rig();
    r.a.sh.set(cp(0, C_LEVEL), -20.0);
    let end = turn(&mut r.a, 3.0, 0.25, false);
    assert!((r.a.sh.p(cp(0, C_LEVEL)) + 14.75).abs() < 0.02, "a quarter turn is +5.25 dB: {}", r.a.sh.p(cp(0, C_LEVEL)));
    turn(&mut r.a, end, 0.25, true);
    assert!((r.a.sh.p(cp(0, C_LEVEL)) + 13.7).abs() < 0.02, "L1: +1.05 dB: {}", r.a.sh.p(cp(0, C_LEVEL)));
    // counter-clockwise goes down; FADER SPEED scales it
    r.a.sh.set(G_FADER_RATIO, 0.7);
    let before = r.a.sh.p(cp(0, C_LEVEL));
    turn(&mut r.a, 0.0, -0.25, false);
    assert!((r.a.sh.p(cp(0, C_LEVEL)) - (before - 10.5)).abs() < 0.02, "{}", r.a.sh.p(cp(0, C_LEVEL)));
}

#[test]
fn the_platter_does_not_jump_on_grab_release_or_a_change_of_focus() {
    let mut r = rig();
    r.a.sh.set(cp(0, C_LEVEL), -10.0);
    r.a.sh.set(cp(2, C_LEVEL), -30.0);
    // the platter is somewhere (angle 123.4); putting a hand on it moves nothing
    for _ in 0..5 {
        r.a.tick(&pin(123.4, true, false));
    }
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), -10.0);
    // a hand that is not on it does not move it either, however the platter spins
    for k in 0..30 {
        r.a.tick(&pin(123.4 + k as f64, false, false));
    }
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), -10.0);
    // grab again at a very different angle: still nothing
    for _ in 0..5 {
        r.a.tick(&pin(-50.0, true, false));
    }
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), -10.0);
    // the focus moves to MIC 3 while the hand is on: MIC 3 does not jump to where MIC 1 was, MIC 1 stays
    r.a.do_act(Act::Chan(2));
    for _ in 0..5 {
        r.a.tick(&pin(-50.0, true, false));
    }
    assert_eq!(r.a.sh.p(cp(2, C_LEVEL)), -30.0, "the new focus starts where it is");
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), -10.0);
    // and it then rides relative to that
    turn(&mut r.a, -50.0, 0.25, false);
    assert!((r.a.sh.p(cp(2, C_LEVEL)) + 24.75).abs() < 0.02, "{}", r.a.sh.p(cp(2, C_LEVEL)));
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), -10.0);
    // the dial moved it meanwhile: the platter carries on from the dial's value, no jump back
    let mut k = Input::default();
    k.knob1 = 4;
    k.platter = reading(10.0, false);
    r.a.tick(&k);
    let v = r.a.sh.p(cp(2, C_LEVEL));
    assert!((v + 22.75).abs() < 0.02, "{v}");
    for _ in 0..3 {
        r.a.tick(&pin(10.0, true, false));
    }
    assert!((r.a.sh.p(cp(2, C_LEVEL)) - v).abs() < 0.001);
    // the master is a fader too
    r.a.do_act(Act::Chan(N_CH));
    r.a.sh.set(G_MASTER, -3.0);
    for _ in 0..3 {
        r.a.tick(&pin(5.0, true, false));
    }
    assert_eq!(r.a.sh.p(G_MASTER), -3.0);
    turn(&mut r.a, 5.0, 0.25, false);
    assert!((r.a.sh.p(G_MASTER) - 2.25).abs() < 0.02, "{}", r.a.sh.p(G_MASTER));
}

#[test]
fn the_value_glides_with_a_35_ms_slew_and_does_not_overshoot() {
    let mut r = rig();
    r.a.sh.set(cp(0, C_LEVEL), -30.0);
    for _ in 0..3 {
        r.a.tick(&pin(0.0, true, false));
    }
    // a sudden quarter turn in one frame: +5.25 dB wanted
    let mut seen = Vec::new();
    r.a.tick(&pin(std::f64::consts::FRAC_PI_2, true, false));
    seen.push(r.a.sh.p(cp(0, C_LEVEL)) + 30.0);
    for _ in 0..14 {
        r.a.tick(&pin(std::f64::consts::FRAC_PI_2, true, false));
        seen.push(r.a.sh.p(cp(0, C_LEVEL)) + 30.0);
    }
    assert!(seen[0] > 0.2 * 5.25 && seen[0] < 0.55 * 5.25, "the first frame moves part of it: {}", seen[0]);
    assert!(seen[1] > 0.5 * 5.25 && seen[1] < 0.75 * 5.25, "63 % after about 35 ms: {}", seen[1]);
    assert!(seen.windows(2).all(|w| w[1] >= w[0] - 1e-6), "monotonic: {seen:?}");
    assert!(seen.iter().all(|v| *v <= 5.25 + 1e-4), "no overshoot");
    assert!(seen[12] > 5.25 * 0.97, "settled in a quarter of a second: {}", seen[12]);
    assert!(ride::SLEW_SECS >= 0.02 && ride::SLEW_SECS <= 0.05);
}

#[test]
fn the_ends_clamp_and_do_not_wind_up() {
    let mut r = rig();
    r.a.sh.set(cp(0, C_LEVEL), 0.0);
    let end = turn(&mut r.a, 0.0, 10.0, false);
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), 12.0, "the top is +12 dB");
    // turning back by a quarter moves at once by 5.25 dB: the ten turns did not wind anything up
    turn(&mut r.a, end, -0.25, false);
    assert!((r.a.sh.p(cp(0, C_LEVEL)) - 6.75).abs() < 0.02, "{}", r.a.sh.p(cp(0, C_LEVEL)));
    let end = turn(&mut r.a, 0.0, -20.0, false);
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), -60.0, "the bottom is off");
    turn(&mut r.a, end, 0.25, false);
    assert!((r.a.sh.p(cp(0, C_LEVEL)) + 54.75).abs() < 0.02);
    // and a slider at its end does the same
    let mut r = rig();
    r.a.sh.set(cp(0, C_PURIFY), 0.95);
    r.a.focus = Focus::Ctl(cp(0, C_PURIFY));
    turn(&mut r.a, 0.0, 5.0, false);
    assert_eq!(r.a.sh.p(cp(0, C_PURIFY)), 1.0);
}

#[test]
fn the_platter_rides_the_slider_that_was_touched_last() {
    let mut r = rig();
    r.a.sel_ch = 0;
    // a touch on PURIFY (the CLEANUP panel) makes it the focus
    let w = r.a.wide_ws().into_iter().find(|w| matches!(&w.kind, crate::ui_kit::wide_kit::Kind::Slider { id, .. } if *id == cp(0, C_PURIFY))).unwrap();
    let view = 4.0 * 720.0 - 48.0;
    r.a.pointer_wide(w.r.x as f32 + w.r.w as f32 * 0.5 - view, w.r.y as f32 + 24.0, view);
    r.a.pointer_wide(-1.0, -1.0, view);
    assert_eq!(r.a.focus, Focus::Ctl(cp(0, C_PURIFY)));
    let v = r.a.sh.p(cp(0, C_PURIFY));
    for _ in 0..3 {
        r.a.tick(&pin(2.0, true, false));
    }
    assert_eq!(r.a.sh.p(cp(0, C_PURIFY)), v, "no jump");
    turn(&mut r.a, 2.0, 0.25, false);
    // a quarter turn moves 35 % / 4 of the range
    assert!((r.a.sh.p(cp(0, C_PURIFY)) - (v + 0.0875)).abs() < 0.005, "{} from {v}", r.a.sh.p(cp(0, C_PURIFY)));
    // a yes/no or a pick is not ridden
    r.a.focus = Focus::Ctl(cp(0, C_CLEAN));
    let c = r.a.sh.p(cp(0, C_CLEAN));
    turn(&mut r.a, 0.0, 1.0, false);
    assert_eq!(r.a.sh.p(cp(0, C_CLEAN)), c);
    assert_eq!(r.a.platter().unwrap(), crate::platter::Motor::OFF);
    // selecting a channel puts the focus back on its fader
    r.a.do_act(Act::Chan(1));
    assert_eq!(r.a.focus, Focus::Level);
}

#[test]
fn the_motor_has_a_detent_at_zero_db_and_walls_at_the_ends() {
    let mut r = rig();
    r.a.sh.set(cp(0, C_LEVEL), -6.0);
    for _ in 0..3 {
        r.a.tick(&pin(1.0, true, false));
    }
    // away from 0 dB: walls at the ends of the range, +12 dB is 18 dB up (0.857 turns), -60 dB is 54 dB down
    match r.a.platter().unwrap().haptic {
        Haptic::Stops { lo, hi, .. } => {
            assert!((hi - 1.0 - 18.0 / 21.0 * std::f64::consts::TAU).abs() < 0.01, "{hi}");
            assert!((1.0 - lo - 54.0 / 21.0 * std::f64::consts::TAU).abs() < 0.01, "{lo}");
        }
        h => panic!("walls expected, got {h:?}"),
    }
    // inside +-0.8 dB of 0: a spring at the angle of 0 dB
    r.a.sh.set(cp(0, C_LEVEL), 0.5);
    r.a.tick(&pin(1.0, true, false));
    match r.a.platter().unwrap().haptic {
        Haptic::Spring { centre, strength } => {
            assert!((centre - (1.0 - 0.5 / 21.0 * std::f64::consts::TAU)).abs() < 0.01, "{centre}");
            assert!(strength * (0.8 / 21.0 * std::f64::consts::TAU as f32) <= ride::TORQUE_LIMIT + 0.01, "the spring stays inside the torque limit at the edge of the window");
        }
        h => panic!("a detent expected, got {h:?}"),
    }
    assert!(r.a.platter().unwrap().torque <= ride::TORQUE_LIMIT);
    // let go inside the window: the level lands on exactly 0 dB
    r.a.tick(&pin(1.0, false, false));
    for _ in 0..40 {
        r.a.tick(&pin(1.0, false, false));
    }
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), 0.0);
    // let go outside it: it stays where it is
    r.a.sh.set(cp(0, C_LEVEL), -3.0);
    for _ in 0..3 {
        r.a.tick(&pin(1.0, true, false));
    }
    for _ in 0..40 {
        r.a.tick(&pin(1.0, false, false));
    }
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), -3.0);
    // a platter that is not there asks for nothing
    let mut i = Input::default();
    i.platter = Reading::default();
    r.a.tick(&i);
    assert_eq!(r.a.platter().unwrap(), crate::platter::Motor::OFF);
}

#[test]
fn podcast_keeps_the_platter_and_the_platter_does_not_pan_the_view() {
    let r = rig();
    assert!(r.a.platter().is_some(), "Podcast answers for the platter");
    assert!(r.a.wide().is_some());
    // the shell's rule: a wide app that keeps the platter keeps it, until the player sets the tile to PAN
    assert_eq!(platter_owner_with(true, false, false, false, r.a.platter().is_some()), Owner::App);
    assert_eq!(platter_owner_with(true, false, false, true, r.a.platter().is_some()), Owner::Toggle);
    // an app that kept it and did not need the shell would make the platter pan; Podcast is not that
    assert_ne!(platter_owner_with(true, false, false, false, r.a.platter().is_some()), Owner::Platter);
    // the view is panned by R1, the panel hop and the bar, none of which is the platter: turning it moves no panel
    let mut a = rig().a;
    for k in 0..60 {
        a.tick(&pin(k as f64 * 0.2, true, false));
    }
    assert!(a.core.take_focus().is_none());
    assert_eq!(a.core.take_hop(), 0);
    // R1 still goes to the next panel
    let mut i = Input::default();
    i.shoulder_press[1] = true;
    a.tick(&i);
}

#[test]
fn the_mix_panel_says_what_the_platter_rides() {
    let mut r = rig();
    r.a.sh.set(cp(0, C_LEVEL), -4.0);
    let t = |r: &Rig| -> String { r.a.wide_ws().iter().filter_map(|w| if let crate::ui_kit::wide_kit::Kind::Text { s, .. } = &w.kind { Some(s.clone()) } else { None }).collect::<Vec<_>>().join(" | ") };
    let text = t(&r);
    assert!(text.contains("PLATTER RIDES MIC 1 LEVEL") && text.contains("-4.0 dB") && text.contains("L1 = FINE") && text.contains("0 DB DETENT"), "{text}");
    r.a.do_act(Act::Chan(N_CH));
    assert!(t(&r).contains("PLATTER RIDES MASTER LEVEL"));
    // the faders are still big enough and the touch map is still sound
    let bad = crate::ui_kit::wide_kit::audit(&r.a.wide_ws(), wide::SPEC.count());
    assert!(bad.is_empty(), "{bad:#?}");
    let _ = Target { id: 0, min: 0.0, max: 1.0, per_turn: 1.0, detent: None };
}

use super::tests::Rig;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::Ordering::Relaxed;
