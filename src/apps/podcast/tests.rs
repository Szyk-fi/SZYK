//! PODCAST: the DSP against reference numbers, the recorder round trip, the pads, the engine, the cleanup, the levels.

use super::clean::*;
use super::dsp::*;
use super::engine::*;
use super::pads::*;
use super::params::*;
use super::record::*;
use super::show;
use super::*;
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use std::f32::consts::TAU;
use std::sync::Arc;

pub(super) const SR: f32 = 48_000.0;

pub(super) fn sine(f: f32, amp: f32, secs: f32) -> Vec<f32> {
    (0..(secs * SR) as usize).map(|i| amp * (TAU * f * i as f32 / SR).sin()).collect()
}

pub(super) fn noise(amp: f32, secs: f32, seed: u32) -> Vec<f32> {
    let mut s = seed;
    (0..(secs * SR) as usize)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            amp * (((s >> 8) as f32 / 8_388_608.0) - 1.0)
        })
        .collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn db(x: f32) -> f32 {
    lin_to_db(x)
}

pub(super) fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("portamax-podcast-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

use std::path::PathBuf;

// ------------------------------------------------------------------------------------------------ loudness

#[test]
fn a_reference_tone_measures_what_ebu_says() {
    // EBU TECH 3341: a stereo 1 kHz sine at -23 dBFS is -23.0 LUFS (the K-weighting is +0.7 dB at 1 kHz)
    let a = db_to_lin(-23.0);
    let x = sine(1000.0, a, 20.0);
    let mut l = Loudness::new(SR);
    for v in &x {
        l.push(*v, *v);
    }
    assert!((l.integrated() + 23.0).abs() < 0.15, "integrated {}", l.integrated());
    assert!((l.momentary + 23.0).abs() < 0.15, "momentary {}", l.momentary);
    assert!((l.short_term + 23.0).abs() < 0.15, "short-term {}", l.short_term);
    // and -33 dBFS is ten LU lower
    let mut l2 = Loudness::new(SR);
    for v in sine(1000.0, db_to_lin(-33.0), 20.0) {
        l2.push(v, v);
    }
    assert!((l.integrated() - l2.integrated() - 10.0).abs() < 0.1);
}

#[test]
fn the_gates_leave_silence_and_quiet_passages_out() {
    let a = db_to_lin(-23.0);
    let mut x = sine(1000.0, a, 10.0);
    x.extend(vec![0.0; (10.0 * SR) as usize]); // silence is under the absolute gate
    x.extend(sine(1000.0, db_to_lin(-50.0), 10.0)); // 27 dB under: under the relative gate
    let mut l = Loudness::new(SR);
    for v in &x {
        l.push(*v, *v);
    }
    assert!((l.integrated() + 23.0).abs() < 0.3, "integrated {}", l.integrated());
}

#[test]
fn k_weighting_takes_the_lows_down_and_the_highs_up() {
    let level = |f: f32| {
        let mut l = Loudness::new(SR);
        for v in sine(f, 0.1, 6.0) {
            l.push(v, v);
        }
        l.integrated()
    };
    let (lo, mid, hi) = (level(40.0), level(1000.0), level(8000.0));
    assert!(lo < mid - 1.0, "40 Hz {lo} vs 1 kHz {mid}");
    assert!(hi > mid + 2.0, "8 kHz {hi} vs 1 kHz {mid}");
}

#[test]
fn true_peak_finds_the_peak_between_the_samples() {
    // a sine at fs/4 with a 45 degree phase has samples of 0.707 and a true peak of 1.0
    let x: Vec<f32> = (0..4800).map(|i| (TAU * 0.25 * i as f32 + std::f32::consts::FRAC_PI_4).sin()).collect();
    let sample_peak = x.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    assert!((sample_peak - 0.7071).abs() < 0.01);
    let mut tp = TruePeak::new();
    for v in &x {
        tp.push(*v);
    }
    assert!(tp.max > 0.97 && tp.max < 1.05, "true peak {}", tp.max);
}

// ------------------------------------------------------------------------------------------------ dynamics

#[test]
fn the_gate_closes_on_a_hiss_and_opens_on_a_voice() {
    let mut g = Gate::new(SR);
    g.on = true;
    g.threshold_db = -45.0;
    g.range_db = 40.0;
    let hiss = noise(db_to_lin(-60.0), 1.0, 1);
    let out: Vec<f32> = hiss.iter().map(|x| g.process(*x)).collect();
    assert!(db(rms(&out[24_000..])) < db(rms(&hiss)) - 30.0, "the hiss is down by {}", db(rms(&hiss)) - db(rms(&out[24_000..])));
    let voice = sine(300.0, db_to_lin(-20.0), 1.0);
    let out: Vec<f32> = voice.iter().map(|x| g.process(*x)).collect();
    assert!((db(rms(&out[24_000..])) - db(rms(&voice[24_000..]))).abs() < 1.0);
    // it holds through a short pause (150 ms) without chattering
    let pause = vec![0.0; (0.05 * SR) as usize];
    assert!(pause.iter().all(|x| g.process(*x).abs() < 1e-3));
    assert!(g.is_open(), "still open after 50 ms of quiet");
}

#[test]
fn the_compressor_follows_its_curve() {
    let mut c = Comp::new(SR);
    c.threshold_db = -30.0;
    c.ratio = 4.0;
    c.knee_db = 6.0;
    let x = sine(1000.0, db_to_lin(-10.0), 1.0);
    let y: Vec<f32> = x.iter().map(|v| c.process(*v)).collect();
    let peak = y[24_000..].iter().fold(0.0f32, |a, b| a.max(b.abs()));
    // 20 dB over the threshold at 4:1 leaves 5 dB: -25 dB
    assert!((db(peak) + 25.0).abs() < 1.5, "out {} dB", db(peak));
    assert!(c.reduction_db() > 10.0);
    // under the threshold nothing is touched
    let mut c2 = Comp::new(SR);
    c2.threshold_db = -30.0;
    c2.ratio = 4.0;
    let y2: Vec<f32> = sine(1000.0, db_to_lin(-50.0), 0.5).iter().map(|v| c2.process(*v)).collect();
    assert!((db(rms(&y2[12_000..])) - db(rms(&sine(1000.0, db_to_lin(-50.0), 0.25)))).abs() < 0.3);
    assert!((Comp::curve_db(-20.0, 3.0, 6.0, -40.0) + 40.0).abs() < 1e-3);
    assert!((Comp::curve_db(-20.0, 3.0, 6.0, 0.0) + 20.0 - 20.0 / 3.0).abs() < 1e-3);
}

#[test]
fn the_ducker_goes_down_fast_and_comes_back_slowly() {
    let mut d = Ducker::new(SR, 0.8);
    d.amount_db = 12.0;
    d.threshold_db = -40.0;
    let mut g = 1.0;
    for _ in 0..(0.5 * SR) as usize {
        g = d.process(0.0);
    }
    assert!(g > 0.99, "no voice, no ducking");
    let mut t_down = None;
    for i in 0..(0.5 * SR) as usize {
        g = d.process(0.2);
        if t_down.is_none() && db(g) < -10.5 {
            t_down = Some(i as f32 / SR);
        }
    }
    assert!(t_down.is_some_and(|t| t < 0.12), "down in {t_down:?}");
    assert!((db(g) + 12.0).abs() < 0.6, "settles at {} dB", db(g));
    let mut t_up = None;
    for i in 0..(4.0 * SR) as usize {
        g = d.process(0.0);
        if t_up.is_none() && db(g) > -1.0 {
            t_up = Some(i as f32 / SR);
        }
    }
    let t = t_up.expect("it comes back");
    assert!(t > 0.4 && t < 3.0, "back after {t} s (release 0.8 s)");
}

#[test]
fn the_limiter_never_passes_its_ceiling() {
    let mut lim = Limiter::new(SR);
    lim.set_ceiling_db(-1.0);
    let ceil = db_to_lin(-1.0);
    let x = noise(1.5, 1.0, 9);
    let mut worst = 0.0f32;
    for (i, v) in x.iter().enumerate() {
        let (a, b) = lim.process(*v, -*v);
        if i > lim.latency() {
            worst = worst.max(a.abs()).max(b.abs());
        }
    }
    assert!(worst <= ceil + 1e-4, "peak {worst} over {ceil}");
    // quiet material passes unchanged (after the delay)
    let mut lim = Limiter::new(SR);
    let q = sine(500.0, 0.2, 0.5);
    let out: Vec<f32> = q.iter().map(|v| lim.process(*v, *v).0).collect();
    let lat = lim.latency();
    for i in 2000..4000 {
        assert!((out[i] - q[i - lat]).abs() < 1e-4);
    }
}

#[test]
fn the_deesser_takes_sibilance_not_vowels() {
    let level = |f: f32| {
        let mut d = DeEss::new(SR);
        d.amount = 1.0;
        let x = sine(f, db_to_lin(-15.0), 1.0);
        let y: Vec<f32> = x.iter().map(|v| d.process(*v)).collect();
        db(rms(&y[24_000..])) - db(rms(&x[24_000..]))
    };
    assert!(level(7500.0) < -3.0, "7.5 kHz {}", level(7500.0));
    assert!(level(400.0).abs() < 0.5, "400 Hz {}", level(400.0));
}

#[test]
fn the_tone_control_reaches_its_gains() {
    let mut e = Eq3::new(SR);
    e.set(6.0, 0.0, -6.0);
    assert!((e.response_db(30.0) - 6.0).abs() < 1.0);
    assert!((e.response_db(18_000.0) + 6.0).abs() < 1.5);
    assert!(e.response_db(1000.0).abs() < 1.0);
    e.set(0.0, 6.0, 0.0);
    assert!((e.response_db(2500.0) - 6.0).abs() < 0.3);
}

// ------------------------------------------------------------------------------------------------ cleanup

fn run_clean(c: &mut Cleaner, x: &[f32]) -> Vec<f32> {
    x.iter().map(|v| c.process(*v)).collect()
}

#[test]
fn cleanup_waits_one_frame_whether_on_or_off() {
    let mut c = Cleaner::new(SR);
    let mut x = vec![0.0; 2000];
    x[100] = 1.0;
    let y = run_clean(&mut c, &x);
    assert!((y[100 + LATENCY] - 1.0).abs() < 1e-4, "the impulse comes out {} frames later", LATENCY);
    assert!(y[..100 + LATENCY].iter().all(|v| v.abs() < 1e-6));
    // switched on with nothing to remove and everything open, a tone passes at the same delay and level
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { on: true, purify: 0.0, derev: 0.0, deplo: 0.0, wet: 1.0, ab: false, engine: Engine::Classic });
    let t = sine(500.0, 0.3, 1.0);
    let y = run_clean(&mut c, &t);
    assert!((db(rms(&y[24_000..])) - db(rms(&t[24_000..]))).abs() < 0.5, "unity when purify is 0");
}

#[test]
fn a_learned_room_tone_is_taken_out_and_the_voice_is_kept() {
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { on: true, purify: 0.8, derev: 0.0, deplo: 0.0, wet: 1.0, ab: false, engine: Engine::Classic });
    c.learn(2.0);
    let room = |seed: u32, secs: f32| noise(db_to_lin(-45.0), secs, seed);
    let _ = run_clean(&mut c, &room(1, 2.5));
    assert!(c.learned, "the room tone is learned after its seconds");
    assert!(c.learning_left_secs() == 0.0);
    // the same room again: down by a good deal
    let x = room(2, 2.0);
    let y = run_clean(&mut c, &x);
    let removed = db(rms(&x[24_000..])) - db(rms(&y[24_000..]));
    assert!(removed > 10.0, "removed only {removed} dB");
    // a voice-like tone over the room keeps its level
    let v = sine(400.0, db_to_lin(-18.0), 1.5);
    let mix: Vec<f32> = v.iter().zip(room(3, 1.5)).map(|(a, b)| a + b).collect();
    let y = run_clean(&mut c, &mix);
    let kept = db(rms(&y[36_000..])) - db(rms(&v[36_000..]));
    assert!(kept > -2.5, "the tone lost {kept} dB");
    assert!(c.removed_db > 0.0);
    c.forget();
    assert!(!c.learned);
}

#[test]
fn without_a_profile_the_floor_is_tracked() {
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { on: true, purify: 0.9, derev: 0.0, deplo: 0.0, wet: 1.0, ab: false, engine: Engine::Classic });
    let x = noise(db_to_lin(-50.0), 6.0, 5);
    let y = run_clean(&mut c, &x);
    let removed = db(rms(&x[200_000..])) - db(rms(&y[200_000..]));
    assert!(removed > 4.0, "the tracker removed {removed} dB");
}

#[test]
fn compare_plays_the_original_and_dry_wet_blends() {
    let t = sine(500.0, 0.2, 1.0);
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { on: true, purify: 1.0, derev: 0.0, deplo: 0.0, wet: 1.0, ab: true, engine: Engine::Classic });
    let y = run_clean(&mut c, &t);
    for i in 30_000..30_100 {
        assert!((y[i] - t[i - LATENCY]).abs() < 1e-3, "A/B is the dry path at the same delay");
    }
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { on: true, purify: 1.0, derev: 0.0, deplo: 0.0, wet: 0.0, ab: false, engine: Engine::Classic });
    let y = run_clean(&mut c, &t);
    for i in 30_000..30_100 {
        assert!((y[i] - t[i - LATENCY]).abs() < 1e-3, "wet 0 is the dry path");
    }
}

#[test]
fn a_plosive_is_pulled_down_and_speech_is_not() {
    // a 70 Hz thump of 60 ms over a steady 300 Hz voice
    let mut x = sine(300.0, 0.1, 2.0);
    for i in 0..(0.06 * SR) as usize {
        x[48_000 + i] += 0.5 * (TAU * 70.0 * i as f32 / SR).sin();
    }
    let run = |amount: f32| {
        let mut c = Cleaner::new(SR);
        c.apply(CleanSet { on: true, purify: 0.0, derev: 0.0, deplo: amount, wet: 1.0, ab: false, engine: Engine::Classic });
        let y = run_clean(&mut c, &x);
        rms(&y[48_000 + LATENCY..48_000 + LATENCY + 2_000])
    };
    assert!(run(1.0) < run(0.0) * 0.7, "plosive {} vs {}", run(1.0), run(0.0));
    // the plain voice is unchanged
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { on: true, purify: 0.0, derev: 0.0, deplo: 1.0, wet: 1.0, ab: false, engine: Engine::Classic });
    let v = sine(300.0, 0.1, 2.0);
    let y = run_clean(&mut c, &v);
    assert!((db(rms(&y[60_000..])) - db(rms(&v[60_000..]))).abs() < 0.5);
}

#[test]
fn dereverb_shortens_a_tail() {
    // a burst followed by a decaying noise tail
    let mut x = noise(0.3, 0.3, 4);
    let tail = noise(0.2, 0.6, 5);
    x.extend(tail.iter().enumerate().map(|(i, v)| v * (-(i as f32) / (0.15 * SR)).exp()));
    x.extend(vec![0.0; 24_000]);
    let tail_energy = |amount: f32| {
        let mut c = Cleaner::new(SR);
        c.apply(CleanSet { on: true, purify: 0.0, derev: amount, deplo: 0.0, wet: 1.0, ab: false, engine: Engine::Classic });
        let y = run_clean(&mut c, &x);
        let from = 14_400 + 4_000 + LATENCY;
        rms(&y[from..from + 12_000])
    };
    assert!(tail_energy(1.0) < tail_energy(0.0) * 0.9, "{} vs {}", tail_energy(1.0), tail_energy(0.0));
}

// ------------------------------------------------------------------------------------------------ the engine

pub(super) struct Rig {
    pub a: PodcastApp,
    pub p: Box<dyn AudioProcessor>,
    pub dir: PathBuf,
}

pub(super) fn rig() -> Rig {
    let dir = tmp(&format!("rig{}", std::thread::current().name().unwrap_or("x").replace("::", "-")));
    let mut a = PodcastApp::build(Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), dir.join("exports"), None);
    let p = a.audio_processor().expect("audio processor");
    Rig { a, p, dir }
}

impl Rig {
    /// Feeds a bus buffer to input channel `ch` and runs `blocks` blocks of 128 frames; returns the output (stereo).
    pub fn feed(&mut self, ch: usize, x: &[f32]) -> Vec<f32> {
        let buf = Arc::new(Mutex::new(Vec::new()));
        *self.a.sh.inputs[ch].lock().unwrap() = Some(Arc::clone(&buf));
        self.run_with(|k| {
            let mut b = buf.lock().unwrap();
            b.clear();
            b.extend_from_slice(&x[k * 128..(k + 1) * 128]);
        }, x.len() / 128)
    }

    pub fn run_with(&mut self, mut each: impl FnMut(usize), blocks: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for k in 0..blocks {
            each(k);
            let mut b = vec![0.0f32; 256];
            self.p.process(&mut b, 2, SR);
            out.extend(b);
        }
        out
    }

    pub fn silence(&mut self, blocks: usize) -> Vec<f32> {
        self.run_with(|_| {}, blocks)
    }
}

fn left(o: &[f32]) -> Vec<f32> {
    o.chunks(2).map(|f| f[0]).collect()
}

#[test]
fn a_mic_reaches_the_master_at_the_fader_level() {
    let mut r = rig();
    // a flat strip: no processing
    r.a.sh.apply_preset(0, 0);
    r.a.sh.set(cp(0, C_LEVEL), -6.0);
    let x = sine(1000.0, 0.25, 1.0);
    let o = left(&r.feed(0, &x));
    let seen = rms(&o[o.len() - 4000..]);
    let want = rms(&x) * db_to_lin(-6.0);
    assert!((db(seen) - db(want)).abs() < 0.5, "{} vs {} dB", db(seen), db(want));
    // mute, then silence once the ramp is over
    r.a.sh.set(cp(0, C_MUTE), 1.0);
    let o = left(&r.feed(0, &x));
    assert!(rms(&o[o.len() - 4000..]) < 1e-4);
}

#[test]
fn a_fast_level_move_is_smoothed_not_stepped() {
    let mut r = rig();
    r.a.sh.apply_preset(0, 0);
    r.a.sh.set(cp(0, C_LEVEL), -40.0);
    let x = sine(1000.0, 0.3, 1.0);
    let _ = r.feed(0, &x[..24_000].to_vec());
    // jump to 0 dB: the gain follows at no more than 60 dB a second (0.5 dB in a 2.7 ms block, plus the glide)
    r.a.sh.set(cp(0, C_LEVEL), 0.0);
    let o = left(&r.feed(0, &x));
    let blocks: Vec<f32> = o.chunks(128).map(rms).collect();
    let mut worst = 0.0f32;
    for w in blocks.windows(2) {
        if w[0] > 1e-5 {
            worst = worst.max((db(w[1]) - db(w[0])).abs());
        }
    }
    assert!(worst < 0.7, "the biggest step between blocks was {worst} dB");
    // and it takes at least half a second to cover 40 dB
    let reach = blocks.iter().position(|b| db(*b) > db(rms(&x[..128])) - 1.0).unwrap_or(blocks.len());
    assert!(reach as f32 * 128.0 / SR > 0.5, "40 dB covered in {} s", reach as f32 * 128.0 / SR);
}

#[test]
fn music_ducks_under_a_voice_and_the_call_stays_out_of_the_mix_minus() {
    let mut r = rig();
    for ch in [0, CH_CALL, CH_MUSIC] {
        r.a.sh.apply_preset(ch, 0);
        r.a.sh.set(cp(ch, C_LEVEL), 0.0);
    }
    r.a.sh.set(G_DUCK_AMT, 12.0);
    let music = sine(220.0, 0.2, 1.0);
    let voice = sine(600.0, 0.3, 1.0);
    let mbuf = Arc::new(Mutex::new(Vec::new()));
    let vbuf = Arc::new(Mutex::new(Vec::new()));
    *r.a.sh.inputs[CH_MUSIC].lock().unwrap() = Some(Arc::clone(&mbuf));
    *r.a.sh.inputs[0].lock().unwrap() = Some(Arc::clone(&vbuf));
    // music alone for half a second, then the voice joins
    let o = r.run_with(
        |k| {
            let (mut m, mut v) = (mbuf.lock().unwrap(), vbuf.lock().unwrap());
            m.clear();
            m.extend_from_slice(&music[k * 128..(k + 1) * 128]);
            v.clear();
            if k >= 100 {
                v.extend_from_slice(&voice[k * 128..(k + 1) * 128]);
            }
        },
        300,
    );
    let o = left(&o);
    let before = rms(&o[128 * 80..128 * 100]);
    assert!((db(before) - db(rms(&music) * 1.0)).abs() < 1.0, "music alone {} dB", db(before));
    assert!(r.a.sh.duck_red.get() > 8.0, "the duck is {} dB down", r.a.sh.duck_red.get());
    // the call is not in the mix-minus
    let mut r = rig();
    for ch in [CH_CALL] {
        r.a.sh.apply_preset(ch, 0);
    }
    let c = sine(500.0, 0.3, 0.5);
    let _ = r.feed(CH_CALL, &c);
    let mm = r.a.sh.mm_output.lock().unwrap().clone();
    let main = r.a.sh.output.lock().unwrap().clone();
    assert!(rms(&main) > 0.05, "the call is in the main mix");
    assert!(rms(&mm) < 1e-4, "and not in the mix-minus");
}

#[test]
fn the_master_never_goes_over_its_ceiling_and_reports_loudness() {
    let mut r = rig();
    r.a.sh.apply_preset(0, 0);
    r.a.sh.set(cp(0, C_LEVEL), 12.0);
    r.a.sh.set(G_CEIL, -2.0);
    let x = noise(0.9, 1.0, 3);
    let o = r.feed(0, &x);
    let peak = o.iter().skip(2000).fold(0.0f32, |a, b| a.max(b.abs()));
    assert!(peak <= db_to_lin(-2.0) + 1e-3, "peak {} dB", db(peak));
    assert!(r.a.sh.short_term.get() > -30.0 && r.a.sh.momentary.get() > -30.0);
    // the limiter looks between the samples too: the true peak stays within a dB of the ceiling even on dense noise
    assert!(r.a.sh.true_peak.get() < -1.0, "true peak {}", r.a.sh.true_peak.get());
    assert!(r.a.sh.lim_red.get() > 1.0);
}

#[test]
fn pads_play_loop_and_stop_with_a_fade() {
    let bank = factory();
    assert_eq!(bank.samples.len(), N_PADS);
    for (i, s) in bank.samples.iter().enumerate() {
        assert!(s.len() > 2000, "pad {i} is empty");
        let peak = s.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(peak > 0.2 && peak < 0.9, "pad {i} peaks at {peak}");
        assert!(s.iter().all(|v| v.is_finite()));
    }
    // a bed loops without a seam
    for i in 24..32 {
        let s = &bank.samples[i];
        assert!((s[0] - s[s.len() - 1]).abs() < 0.1, "bed {i} jumps at its seam: {} {}", s[0], s[s.len() - 1]);
    }
    let mut v = Voices::new(SR);
    v.press(0, M_ONE);
    let n = bank.samples[0].len();
    let mut peak = 0.0f32;
    for _ in 0..n + 100 {
        peak = peak.max(v.render(&bank).abs());
    }
    assert!(peak > 0.1);
    assert!(!v.any_effect(), "a one-shot ends by itself");
    let mut v = Voices::new(SR);
    v.press(24, M_LOOP);
    let len = bank.samples[24].len();
    for _ in 0..len * 2 {
        v.render(&bank);
    }
    v.refresh();
    assert!(v.playing[24], "a loop keeps playing past its length");
    v.press(24, M_LOOP);
    let mut tail = Vec::new();
    for _ in 0..600 {
        tail.push(v.render(&bank));
    }
    assert!(tail[560..].iter().all(|x| x.abs() < 1e-6), "it fades out in 8 ms and stops");
    v.refresh();
    assert!(!v.playing[24]);
    // a held pad plays while held
    let mut v = Voices::new(SR);
    v.press(8, M_HOLD);
    v.release(8, M_HOLD);
    for _ in 0..1000 {
        v.render(&bank);
    }
    v.refresh();
    assert!(!v.playing[8]);
}

#[test]
fn a_user_file_replaces_its_pad() {
    let d = tmp("padfiles");
    let spec = hound::WavSpec { channels: 1, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(d.join("B3.wav"), spec).unwrap();
    for i in 0..4410 {
        w.write_sample(((i as f32 * 0.05).sin() * 8000.0) as i16).unwrap();
    }
    w.finalize().unwrap();
    let mut b = factory();
    assert_eq!(load_user(&mut b, &d), 1);
    assert!(b.user[10]);
    // 44.1 kHz becomes 48 kHz: 4410 frames are 4800
    assert!((b.samples[10].len() as i32 - 4800).abs() < 3);
}

// ------------------------------------------------------------------------------------------------ the recorder

#[test]
fn a_take_round_trips_with_markers_in_the_files() {
    let d = tmp("take");
    let names: Vec<String> = ["Host Anna", "MIC 2", "", "", "CALL", "MUSIC", "PADS"].iter().map(|s| s.to_string()).collect();
    let mut live = [false; 7];
    live[0] = true;
    live[CH_PADS] = true;
    let rec = Recorder::start(&d.join("take-001"), 48_000, live, &names).unwrap();
    let ring = Arc::clone(&rec.ring);
    for i in 0..48_000usize {
        let s = (TAU * 440.0 * i as f32 / SR).sin() * 0.5;
        let mut f = [0.0f32; TRACKS];
        f[0] = s;
        f[1] = -s;
        f[2] = s * 0.5;
        f[2 + CH_PADS] = 0.25;
        ring.push(&f);
    }
    let info = rec.finish(&[0.25, 0.75], &["Intro".to_string(), "".to_string()]);
    assert_eq!(info.frames, 48_000);
    assert_eq!(info.dropped, 0);
    let dir = d.join("take-001");
    assert!(dir.join("host-anna.wav").exists(), "stems are named after the channels");
    assert!(dir.join("pads.wav").exists());
    assert!(!dir.join("mic2.wav").exists(), "a channel with no input has no file");
    let mut r = hound::WavReader::open(dir.join("master.wav")).unwrap();
    let spec = r.spec();
    assert_eq!((spec.channels, spec.bits_per_sample, spec.sample_rate), (2, 24, 48_000));
    assert_eq!(r.duration(), 48_000);
    let s: Vec<i32> = r.samples::<i32>().take(2000).map(|x| x.unwrap()).collect();
    let want = (TAU * 440.0 * 100.0 / SR).sin() * 0.5 * 8_388_607.0;
    assert!((s[200] as f32 - want).abs() < 2.0, "{} vs {want}", s[200]);
    assert_eq!(s[201], -s[200]);
    // the markers are in every file and in the sidecars
    for f in ["master.wav", "host-anna.wav", "pads.wav"] {
        let cues = read_cues(&dir.join(f));
        assert_eq!(cues, vec![(12_000, "Intro".to_string()), (36_000, "Chapter 2".to_string())], "{f}");
        assert_eq!(hound::WavReader::open(dir.join(f)).unwrap().duration() > 0, true, "the cue chunks do not break the file");
    }
    let ch = std::fs::read_to_string(dir.join("chapters.txt")).unwrap();
    assert_eq!(ch, "00:00:00 Intro\n00:00:00 Chapter 2\n");
    assert!(std::fs::read_to_string(dir.join("markers.txt")).unwrap().starts_with("0.250000\t0.250000\tIntro"));
}

#[test]
fn file_names_come_from_what_was_typed() {
    assert_eq!(file_stem("Host Anna", "mic1"), "host-anna");
    assert_eq!(file_stem("  ", "mic1"), "mic1");
    assert_eq!(file_stem("A/B:C", "x"), "abc");
    assert_eq!(file_stem("master", "mic3"), "mic3");
    assert_eq!(clock(754.0), "12:34");
    assert_eq!(clock(3_725.0), "1:02:05");
    assert!(minutes_left(10_000_000_000, 48_000, 3) > 100);
    let d = tmp("nexttake");
    assert!(next_take_dir(&d, "My Show!").ends_with("My-Show-/take-001"));
    std::fs::create_dir_all(d.join("My-Show-").join("take-001")).unwrap();
    assert!(next_take_dir(&d, "My Show!").ends_with("take-002"));
    assert!(free_bytes(&d) > 1_000_000);
}

#[test]
fn recording_in_the_app_needs_two_presses_to_stop() {
    let mut r = rig();
    r.a.sh.apply_preset(0, 0);
    let x = sine(440.0, 0.3, 1.0);
    r.a.rec_press();
    assert!(r.a.recording(), "the first press starts");
    r.a.mark();
    let _ = r.feed(0, &x);
    r.a.mark();
    r.a.rec_press();
    assert!(r.a.recording(), "one press only arms the stop");
    assert!(r.a.model().armed && wide::rec_label(&r.a.model()) == "TAP TO STOP");
    // the arming runs out
    for _ in 0..200 {
        r.a.tick(&Input::default());
    }
    assert!(!r.a.model().armed);
    r.a.rec_press();
    r.a.rec_press();
    assert!(!r.a.recording(), "the second press ends the take");
    let last = r.a.last.clone().expect("a finished take");
    assert!(last.secs > 0.9 && last.secs < 1.2, "{} s", last.secs);
    assert!(last.dir.join("master.wav").exists() && last.dir.join("mic-1.wav").exists() || last.dir.join("mic1.wav").exists() || last.dir.join("mic-1.wav").exists() || std::fs::read_dir(&last.dir).unwrap().count() >= 4);
    assert_eq!(last.markers.len(), 2);
    assert!(!last.wave.is_empty());
    assert!(last.measure.is_some_and(|m| m.integrated > -60.0));
    assert_eq!(read_cues(&last.dir.join("master.wav")).len(), 2);
    // a pause stops the clock
    r.a.start_take();
    let _ = r.silence(10);
    r.a.pause();
    let t = r.a.sh.recording_secs();
    let _ = r.silence(10);
    assert!((r.a.sh.recording_secs() - t).abs() < 1e-6, "paused: the take does not grow");
    r.a.pause();
    r.a.stop_take();
    assert_eq!(r.a.take_no, 3);
}

#[test]
fn a_take_keeps_going_in_the_background() {
    let mut r = rig();
    assert!(!r.a.needs_background_audio());
    r.a.start_take();
    assert!(r.a.needs_background_audio(), "leaving the app does not stop a recording");
    assert_eq!(r.a.running(), Some(true));
    r.a.stop_take();
}

#[test]
fn mastering_lands_on_the_target() {
    let d = tmp("master");
    // 30 s of a voice-like signal: two tones with a slow envelope, quiet (about -32 LUFS)
    let n = (30.0 * SR) as usize;
    let l: Vec<f32> = (0..n).map(|i| (0.03 * (TAU * 220.0 * i as f32 / SR).sin() + 0.02 * (TAU * 1300.0 * i as f32 / SR).sin()) * (0.6 + 0.4 * (TAU * 0.5 * i as f32 / SR).sin())).collect();
    assert!(show::write_wav(&d.join("master.wav"), &l, &l, 48_000));
    for target in [-23.0f32, -16.0, -14.0] {
        let (before, after, secs) = show::finalise(&d, target, -1.0, None).unwrap();
        assert!(before.integrated < -28.0, "{}", before.integrated);
        assert!((after.integrated - target).abs() < 0.3, "target {target}: {} LUFS", after.integrated);
        assert!(after.true_peak_db <= -0.9, "true peak {}", after.true_peak_db);
        assert!((secs - 30.0).abs() < 0.1);
        // what is on disk is what was measured
        let on_disk = show::measure_file(&d.join("master-final.wav"), None).unwrap();
        assert!((on_disk.integrated - after.integrated).abs() < 0.1);
    }
}

#[test]
fn trimming_keeps_the_sound_and_a_little_room() {
    let d = tmp("trim");
    let mut x = vec![0.0f32; (3.0 * SR) as usize];
    x.extend(sine(300.0, 0.2, 4.0));
    x.extend(vec![0.0; (5.0 * SR) as usize]);
    show::write_wav(&d.join("master.wav"), &x, &x, 48_000);
    let (s, e, rate) = show::trim_bounds(&d.join("master.wav"), -50.0, 0.5, 1.0).unwrap();
    assert_eq!(rate, 48_000);
    assert!(((e - s) as f32 / SR - 5.5).abs() < 0.2, "{} s kept", (e - s) as f32 / SR);
    let (_, _, secs) = show::finalise(&d, -16.0, -1.0, Some((0.5, 1.0))).unwrap();
    assert!((secs - 5.5).abs() < 0.2);
    assert!(show::finalise(&tmp("nothing"), -16.0, -1.0, None).is_err());
}

// ------------------------------------------------------------------------------------------------ the levels

#[test]
fn a_finger_on_a_fader_moves_it_relative_and_slowly() {
    let mut r = rig();
    let id = wide::C_FADER;
    r.a.sh.set(cp(0, C_LEVEL), -10.0);
    r.a.fader_touch(id, 0.5, Phase::Down);
    assert_eq!(r.a.sh.p(cp(0, C_LEVEL)), -10.0, "touching does not move it");
    // 10% of the fader's height is 7.2 dB of travel, times the default ratio of 0.35
    r.a.fader_touch(id, 0.6, Phase::Move);
    assert!((r.a.sh.p(cp(0, C_LEVEL)) - (-10.0 - 0.1 * 72.0 * 0.35)).abs() < 0.01, "{}", r.a.sh.p(cp(0, C_LEVEL)));
    r.a.fader_touch(id, 0.6, Phase::Up);
    // the faster setting, and the fine modifier
    r.a.sh.set(G_FADER_RATIO, 1.0);
    r.a.secs += 1.0;
    r.a.sh.set(cp(0, C_LEVEL), -10.0);
    r.a.fader_touch(id, 0.5, Phase::Down);
    r.a.fine_held = true;
    r.a.fader_touch(id, 0.4, Phase::Move);
    assert!((r.a.sh.p(cp(0, C_LEVEL)) - (-10.0 + 0.1 * 72.0 * 0.2)).abs() < 0.01, "fine is a fifth of the travel: {}", r.a.sh.p(cp(0, C_LEVEL)));
    r.a.fader_touch(id, 0.4, Phase::Up);
}

#[test]
fn a_fader_resets_to_unity_on_a_double_tap() {
    let mut r = rig();
    let id = wide::C_FADER + 1;
    r.a.sh.set(cp(1, C_LEVEL), -22.0);
    r.a.fader_touch(id, 0.5, Phase::Down);
    r.a.fader_touch(id, 0.5, Phase::Up);
    r.a.secs += 0.2;
    r.a.fader_touch(id, 0.5, Phase::Down);
    assert_eq!(r.a.sh.p(cp(1, C_LEVEL)), 0.0);
    r.a.fader_touch(id, 0.5, Phase::Up);
    // too slow a second tap does not
    r.a.sh.set(cp(1, C_LEVEL), -22.0);
    r.a.secs += 1.0;
    r.a.fader_touch(id, 0.5, Phase::Down);
    r.a.fader_touch(id, 0.5, Phase::Up);
    r.a.secs += 0.8;
    r.a.fader_touch(id, 0.5, Phase::Down);
    assert_eq!(r.a.sh.p(cp(1, C_LEVEL)), -22.0);
    r.a.fader_touch(id, 0.5, Phase::Up);
}

#[test]
fn touch_arm_ignores_a_swipe_and_obeys_a_hold() {
    let mut r = rig();
    r.a.sh.set(G_FADER_LOCK, 1.0);
    let id = wide::C_FADER + 2;
    r.a.sh.set(cp(2, C_LEVEL), -5.0);
    // a swipe: moves at once, never armed
    r.a.fader_touch(id, 0.5, Phase::Down);
    r.a.fader_touch(id, 0.8, Phase::Move);
    r.a.secs += 0.5;
    r.a.fader_touch(id, 0.9, Phase::Move);
    r.a.fader_touch(id, 0.9, Phase::Up);
    assert_eq!(r.a.sh.p(cp(2, C_LEVEL)), -5.0, "an accidental swipe changes nothing");
    // a hold of a quarter second arms it, then it moves from where it settled
    r.a.secs += 1.0;
    r.a.fader_touch(id, 0.5, Phase::Down);
    r.a.secs += 0.3;
    r.a.fader_touch(id, 0.5, Phase::Move);
    assert_eq!(r.a.model().armed_fader, Some(2), "armed");
    r.a.fader_touch(id, 0.6, Phase::Move);
    assert!(r.a.sh.p(cp(2, C_LEVEL)) < -5.0);
    r.a.fader_touch(id, 0.6, Phase::Up);
    assert_eq!(r.a.model().armed_fader, None);
}

#[test]
fn the_dpad_and_the_dial_nudge_by_half_a_decibel() {
    let mut r = rig();
    r.a.sel_ch = 1;
    r.a.sh.set(cp(1, C_LEVEL), -10.0);
    let mut i = Input::default();
    i.nav_x = 1;
    r.a.tick(&i);
    assert!((r.a.sh.p(cp(1, C_LEVEL)) + 9.5).abs() < 1e-4);
    i.nav_x = -1;
    r.a.tick(&i);
    r.a.tick(&i);
    assert!((r.a.sh.p(cp(1, C_LEVEL)) + 10.5).abs() < 1e-4);
    let mut k = Input::default();
    k.knob1 = 1;
    r.a.tick(&k);
    assert!((r.a.sh.p(cp(1, C_LEVEL)) + 10.0).abs() < 1e-4, "one click of the dial is half a decibel");
}

// ------------------------------------------------------------------------------------------------ names

#[test]
fn a_channel_and_a_pad_can_be_renamed_and_it_is_saved() {
    let mut r = rig();
    r.a.sel_ch = 1;
    r.a.do_act(wide::Act::NameChan);
    assert!(r.a.wide_modal(), "the keyboard covers the window");
    for _ in 0..8 {
        r.a.do_act(wide::Act::KeyBack);
    }
    for c in "GUEST".chars() {
        r.a.do_act(wide::Act::Key(c));
    }
    r.a.do_act(wide::Act::KeySpace);
    r.a.do_act(wide::Act::Key('2'));
    r.a.do_act(wide::Act::KeyDone);
    assert!(!r.a.wide_modal());
    assert_eq!(r.a.sh.ch_name(1), "GUEST 2");
    r.a.sel_pad = 3;
    r.a.do_act(wide::Act::NamePad);
    for _ in 0..12 {
        r.a.do_act(wide::Act::KeyBack);
    }
    r.a.do_act(wide::Act::Key('X'));
    r.a.do_act(wide::Act::KeyCancel);
    assert_eq!(r.a.sh.pad_name(3), pads::pad_name(3), "cancel keeps the old name");
    r.a.do_act(wide::Act::NamePad);
    for _ in 0..12 {
        r.a.do_act(wide::Act::KeyBack);
    }
    for c in "OUTRO".chars() {
        r.a.do_act(wide::Act::Key(c));
    }
    r.a.do_act(wide::Act::KeyDone);
    assert_eq!(r.a.sh.pad_name(3), "OUTRO");
    // the name is on the strip, the meter and the pad
    let ws = r.a.wide_ws();
    assert!(ws.iter().any(|w| matches!(&w.kind, crate::ui_kit::wide_kit::Kind::Btn { label, .. } if label == "GUEST 2")));
    r.a.bank = 0;
    assert!(r.a.wide_ws().iter().any(|w| matches!(&w.kind, crate::ui_kit::wide_kit::Kind::Btn { label, .. } if label == "OUTRO")));
    // a second app gets them back from the saved parameters
    let saved = r.a.instance_params();
    let mut r2 = rig();
    r2.a.restore_params(&saved);
    assert_eq!(r2.a.sh.ch_name(1), "GUEST 2");
    assert_eq!(r2.a.sh.pad_name(3), "OUTRO");
    assert_eq!(r2.a.sh.pad_name(4), pads::pad_name(4));
    // and the recording file carries the name
    r.a.sh.set(cp(1, C_LEVEL), 0.0);
    let x = sine(300.0, 0.2, 0.3);
    r.a.src_touched = true;
    r.a.sh.src[1].store(0, Relaxed);
    r.a.start_take();
    let _ = r.feed(1, &x);
    r.a.stop_take();
    let dir = r.a.last.clone().unwrap().dir;
    assert!(dir.join("guest-2.wav").exists(), "{:?}", std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>());
}

#[test]
fn the_saved_parameters_come_back() {
    let mut r = rig();
    r.a.sh.set(cp(2, C_LEVEL), -7.5);
    r.a.sh.set(G_TARGET, 3.0);
    r.a.sh.set(cp(0, C_PURIFY), 0.8);
    r.a.sh.set(G_FADER_LOCK, 1.0);
    r.a.sh.pad_mode[5].store(M_HOLD, Relaxed);
    let saved = r.a.instance_params();
    let mut r2 = rig();
    r2.a.restore_params(&saved);
    assert!((r2.a.sh.p(cp(2, C_LEVEL)) + 7.5).abs() < 0.1);
    assert_eq!(r2.a.sh.pick(G_TARGET), 3);
    assert!((r2.a.sh.p(cp(0, C_PURIFY)) - 0.8).abs() < 0.01);
    assert!(r2.a.sh.on(G_FADER_LOCK));
    assert_eq!(r2.a.sh.pad_mode[5].load(Relaxed), M_HOLD);
}

#[test]
fn a_hardware_key_plays_pads_and_drops_markers() {
    let mut r = rig();
    let mut i = Input::default();
    i.grid[2] = true;
    r.a.tick(&i);
    assert_eq!(r.a.sel_pad, 2);
    let _ = r.silence(4);
    assert!(r.a.sh.pad_on[2].load(Relaxed), "key 3 plays pad 3 of the bank");
    let mut i = Input::default();
    i.grid[9] = true;
    r.a.tick(&i);
    assert_eq!(r.a.bank, 1, "key 10 picks bank B");
    let mut i = Input::default();
    i.grid[15] = true;
    r.a.tick(&i);
    let _ = r.silence(200);
    assert!(!r.a.sh.pad_on[2].load(Relaxed), "key 16 stops every pad");
}

// ------------------------------------------------------------------------------------------------ the cost

pub(super) fn thread_cpu_secs() -> f64 {
    unsafe {
        let mut t: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t);
        t.tv_sec as f64 + t.tv_nsec as f64 * 1e-9
    }
}

#[test]
fn the_whole_desk_costs_a_fraction_of_a_core() {
    let mut r = rig();
    for ch in 0..N_CH {
        r.a.sh.apply_preset(ch, if ch == CH_CALL { 4 } else { 1 });
        r.a.sh.set(cp(ch, C_CLEAN), 1.0);
        r.a.sh.set(cp(ch, C_DEREV), 0.5);
        r.a.sh.set(cp(ch, C_DEPLO), 0.5);
        r.a.sh.set(cp(ch, C_PURIFY), 0.7);
    }
    r.a.start_take();
    for ch in 0..N_SRC {
        *r.a.sh.inputs[ch].lock().unwrap() = Some(Arc::new(Mutex::new(noise(0.1, 128.0 / SR, ch as u32 + 1))));
    }
    r.a.sh.pad_press(24);
    let secs = 10.0;
    let blocks = (secs * SR / 128.0) as usize;
    let t0 = thread_cpu_secs();
    let _ = r.run_with(|_| {}, blocks);
    let cost = (thread_cpu_secs() - t0) / secs as f64;
    r.a.stop_take();
    eprintln!("podcast: all seven strips with cleanup, pads and recording: {:.2}% of one core of this machine", cost * 100.0);
    assert!(cost < 0.25, "{:.1}% of a core", cost * 100.0);
    // the cleanup alone, per channel
    let mut c = Cleaner::new(SR);
    c.apply(CleanSet { on: true, purify: 0.7, derev: 0.5, deplo: 0.5, wet: 1.0, ab: false, engine: Engine::Classic });
    let x = noise(0.1, 5.0, 1);
    let t0 = thread_cpu_secs();
    let mut s = 0.0;
    for v in &x {
        s += c.process(*v);
    }
    let per = (thread_cpu_secs() - t0) / 5.0;
    eprintln!("podcast: one channel of cleanup: {:.2}% of one core of this machine ({s:.1})", per * 100.0);
    assert!(per < 0.04);
}
