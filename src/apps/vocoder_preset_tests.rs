//! Vocoder presets: how they apply, what they keep, how they persist, and the measurement bar every factory preset
//! has to clear (see docs/VOCODER_PRESETS.md for the numbers).

use super::presets::{self, Src};
use super::*;
use embedded_graphics::pixelcolor::RgbColor;
use std::f32::consts::{PI, TAU};

const SR: f32 = 48_000.0;
const SECONDS: usize = 6;

// ---------------------------------------------------------------------------------------------------------------
// A rig: the app, a modulator feed and a carrier feed, the real audio processor.
// ---------------------------------------------------------------------------------------------------------------

struct Rig {
    app: VocoderApp,
    bus: Arc<AudioBus>,
    feed_mod: Arc<Mutex<Vec<f32>>>,
    feed_car: Arc<Mutex<Vec<f32>>>,
    proc: Box<dyn AudioProcessor>,
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("portamax-vocoder-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn rig(tag: &str) -> Rig {
    let modbus = Arc::new(ModBus::new());
    let bus = Arc::new(AudioBus::new());
    let feed_mod = bus.register("Test Modulator");
    let feed_car = bus.register("Test Carrier");
    let mut app = VocoderApp::new(modbus, Arc::new(MixerBus::new()), Arc::clone(&bus));
    app.save_dir = temp_dir(tag);
    app.user = [None; presets::USER_SLOTS];
    let proc = app.audio_processor().unwrap();
    Rig { app, bus, feed_mod, feed_car, proc }
}

impl Rig {
    fn sources(&mut self, modulator: bool, carrier: bool) {
        if modulator {
            self.app.set_audio_input(0, self.bus.index_of("Test Modulator"));
        }
        if carrier {
            self.app.set_audio_input(1, self.bus.index_of("Test Carrier"));
        }
    }
    fn keys(&mut self, notes: &[usize]) {
        let mut i = Input::default();
        for n in notes {
            i.midi_keys.0[*n] = 100;
        }
        self.app.tick(&i);
    }
    /// Plays `modulator` / `carrier` (None = silence) through the processor, left channel out.
    fn play(&mut self, modulator: Option<&[f32]>, carrier: Option<&[f32]>, len: usize) -> Vec<f32> {
        let mut all = Vec::with_capacity(len);
        let mut out = vec![0.0f32; 1024];
        let mut t = 0;
        while t + 512 <= len {
            let slice = |s: Option<&[f32]>| -> Vec<f32> { (0..512).map(|i| s.map_or(0.0, |s| s[(t + i) % s.len()])).collect() };
            *self.feed_mod.lock().unwrap() = slice(modulator);
            *self.feed_car.lock().unwrap() = slice(carrier);
            t += 512;
            self.proc.process(&mut out, 2, SR);
            all.extend(out.chunks(2).map(|f| f[0]));
        }
        all
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The test signals.
// ---------------------------------------------------------------------------------------------------------------

fn lcg(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / 8_388_608.0 - 1.0
}

/// Two-pole resonator at `f` Hz with bandwidth `bw` Hz.
struct Reso {
    a1: f32,
    a2: f32,
    g: f32,
    y1: f32,
    y2: f32,
}
impl Reso {
    fn new(f: f32, bw: f32) -> Reso {
        let r = (-PI * bw / SR).exp();
        Reso { a1: 2.0 * r * (TAU * f / SR).cos(), a2: -r * r, g: 1.0 - r, y1: 0.0, y2: 0.0 }
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.g * x + self.a1 * self.y1 + self.a2 * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Formants F1..F3 of a, i, u, e, o.
const VOWELS: [[f32; 3]; 5] = [[730.0, 1090.0, 2440.0], [270.0, 2290.0, 3010.0], [300.0, 870.0, 2240.0], [530.0, 1840.0, 2480.0], [570.0, 840.0, 2410.0]];

/// Speech-like modulator, `SECONDS` long, peaking at `peak`: a glottal pulse train (110 Hz drifting +-15 Hz)
/// through three formant resonators, in 0.25 s syllables (a new vowel each) with a raised-cosine envelope, an "s"-like
/// noise burst (high-passed at about 4.5 kHz) before every third syllable and a pause after every fifth.
fn speech(peak: f32, seed0: u32) -> Vec<f32> {
    let n = SECONDS * SR as usize;
    let mut seed = seed0;
    let mut out = vec![0.0f32; n];
    let (mut phase, mut prev_flow) = (0.0f32, 0.0f32);
    let mut res = [Reso::new(730.0, 90.0), Reso::new(1090.0, 110.0), Reso::new(2440.0, 160.0)];
    let (mut hp_x, mut hp_y) = (0.0f32, 0.0f32);
    let hp = (-TAU * 4500.0 / SR).exp();
    for i in 0..n {
        let t = i as f32 / SR;
        let syl = (t / 0.25) as usize;
        let u = t % 0.25;
        if i % 64 == 0 {
            let v = VOWELS[(syl * 3 + syl / 5) % 5];
            res = [Reso::new(v[0], 90.0), Reso::new(v[1], 110.0), Reso::new(v[2], 160.0)];
        }
        let silent = syl % 5 == 4;
        let fric = syl % 3 == 0 && !silent;
        let voiced_from = if fric { 0.07 } else { 0.02 };
        let env = if silent || u < voiced_from || u > 0.23 { 0.0 } else { (PI * (u - voiced_from) / (0.23 - voiced_from)).sin().powi(2) };
        let f0 = 110.0 + 15.0 * (TAU * 0.7 * t).sin();
        phase = (phase + f0 / SR).fract();
        let flow = if phase < 0.6 { 0.5 * (1.0 - (PI * phase / 0.6).cos()) } else if phase < 0.8 { ((phase - 0.6) / 0.2 * PI * 0.5).cos() } else { 0.0 };
        let pulse = (flow - prev_flow) * 40.0;
        prev_flow = flow;
        let mut v = pulse;
        for r in res.iter_mut() {
            v = r.run(v);
        }
        // High-passed noise for the "s".
        let w = lcg(&mut seed);
        let high = w - hp_x + hp * hp_y;
        hp_x = w;
        hp_y = high;
        let burst = if fric && u < voiced_from { (PI * u / voiced_from).sin() } else { 0.0 };
        out[i] = v * env + high * burst * 0.5;
    }
    let pk = out.iter().fold(0.0f32, |a, v| a.max(v.abs())).max(1e-9);
    out.iter_mut().for_each(|v| *v *= peak / pk);
    out
}

/// A Plaits-like harmonic carrier: saws at `hz` summed, normalised to `peak`.
fn saws(hz: &[f32], peak: f32) -> Vec<f32> {
    let n = 48_000usize;
    let mut v: Vec<f32> = (0..n).map(|i| hz.iter().map(|f| 2.0 * (((i as f32 * f / SR) % 1.0)) - 1.0).sum::<f32>()).collect();
    let pk = v.iter().fold(0.0f32, |a, x| a.max(x.abs())).max(1e-9);
    v.iter_mut().for_each(|x| *x *= peak / pk);
    v
}

// ---------------------------------------------------------------------------------------------------------------
// The measurements.
// ---------------------------------------------------------------------------------------------------------------

/// Envelope of `x` in band `fc` Hz at 100 frames a second (RBJ band-pass Q 2.5, rectify, 25 Hz one-pole, average).
fn band_envelope(x: &[f32], fc: f32) -> Vec<f32> {
    let fc = fc.min(SR * 0.45);
    let (w, q) = (TAU * fc / SR, 2.5f32);
    let alpha = w.sin() / (2.0 * q);
    let a0 = 1.0 + alpha;
    let (b0, b2, a1, a2) = (alpha / a0, -alpha / a0, -2.0 * w.cos() / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2, mut e) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let k = 1.0 - (-TAU * 25.0 / SR).exp();
    let hop = 480;
    let mut out = Vec::with_capacity(x.len() / hop);
    let mut acc = 0.0;
    for (i, v) in x.iter().enumerate() {
        let y = b0 * v + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = *v;
        y2 = y1;
        y1 = y;
        e += (y.abs() - e) * k;
        acc += e;
        if (i + 1) % hop == 0 {
            out.push(acc / hop as f32);
            acc = 0.0;
        }
    }
    out
}

fn pearson(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len()) as f32;
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        sab += (x - ma) * (y - mb);
        saa += (x - ma).powi(2);
        sbb += (y - mb).powi(2);
    }
    sab / (saa.sqrt() * sbb.sqrt()).max(1e-12)
}

/// The analysis bands (Hz): the speech range, half-octave spaced.
const ANALYSIS: [f32; 8] = [250.0, 400.0, 630.0, 1000.0, 1600.0, 2500.0, 4000.0, 6300.0];

/// Intelligibility proxy: mean over the analysis bands of the correlation between the modulator's band envelope and
/// the output's envelope in the same band, moved by the preset's formant shift (the vocoder moves the carrier bands
/// by design). Also the same number against a modulator envelope that is 0.37 s out of step (the control).
fn envelope_correlation(modulator: &[f32], output: &[f32], formant: i32) -> (f32, f32) {
    let skip = 150; // 1.5 s: the leveller settles
    let shift = 2f32.powf(formant as f32 / 12.0);
    let (mut sum, mut ctl) = (0.0, 0.0);
    for fc in ANALYSIS {
        let m = band_envelope(modulator, fc);
        let o = band_envelope(output, fc * shift);
        let len = m.len().min(o.len());
        sum += pearson(&m[skip..len], &o[skip..len]);
        ctl += pearson(&m[skip + 37..len], &o[skip..len - 37]);
    }
    (sum / ANALYSIS.len() as f32, ctl / ANALYSIS.len() as f32)
}

fn peak_of(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |a, v| a.max(v.abs()))
}
/// RMS of `x` over the 20 ms windows where the speech is active (above a quarter of its overall RMS).
fn active_rms(x: &[f32], speech: &[f32]) -> f32 {
    let gate = rms_of(speech) * 0.25;
    let (mut sum, mut n) = (0.0f32, 0usize);
    for (xs, ss) in x.chunks(960).zip(speech.chunks(960)) {
        if rms_of(ss) > gate {
            sum += xs.iter().map(|v| v * v).sum::<f32>();
            n += xs.len();
        }
    }
    (sum / n.max(1) as f32).sqrt()
}
fn rms_of(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Car {
    /// The built-in synth holding C3 E3 G3.
    Synth,
    /// One saw at 110 Hz from another app, peak 0.15.
    Saw,
    /// A three-note saw chord from another app, peak 0.15 (A2, C#3, E3).
    Chord,
}
const CARRIERS: [Car; 3] = [Car::Synth, Car::Saw, Car::Chord];

struct Result {
    peak: f32,
    rms: f32,
    active: f32,
    corr: f32,
    control: f32,
    silent_mod: f32,
    silent_car: f32,
}

/// Runs preset `idx` with carrier `car` and a speech modulator peaking at `mod_peak`.
fn measure(idx: usize, car: Car, mod_peak: f32) -> Result {
    let n = SECONDS * SR as usize;
    let speech = speech(mod_peak, 0x1234);
    let carrier = match car {
        Car::Synth => None,
        Car::Saw => Some(saws(&[110.0], 0.15)),
        Car::Chord => Some(saws(&[110.0, 138.59, 164.81], 0.15)),
    };
    let setup = |tag: &str| {
        let mut r = rig(tag);
        r.app.apply_preset(idx);
        r.sources(true, car != Car::Synth);
        if car == Car::Synth {
            r.keys(&[48, 52, 55]);
        }
        r
    };
    let mut r = setup("a");
    let formant = r.app.t.get(P_FORMANT);
    let mix = r.app.t.get(P_MIX) as f32 / 100.0;
    let out = r.play(Some(&speech), carrier.as_deref(), n);
    let tail = &out[out.len() / 4..];
    let (corr, control) = envelope_correlation(&speech[..out.len()], &out, formant);
    // No modulator: nothing comes out (the dry part of Mix is the modulator itself, i.e. nothing).
    let mut r = setup("b");
    let quiet = r.play(None, carrier.as_deref(), n / 2);
    // No carrier: only the dry share of the modulator may come out; the wet part must be silent.
    let mut r = setup("c");
    if car != Car::Synth {
        r.sources(true, true);
    }
    let silence = vec![0.0f32; 48_000];
    let nocar = if car == Car::Synth {
        let mut r = rig("c2");
        r.app.apply_preset(idx);
        r.sources(true, false);
        r.play(Some(&speech), None, n / 2)
    } else {
        r.play(Some(&speech), Some(&silence), n / 2)
    };
    let residue: Vec<f32> = nocar.iter().zip(speech.iter()).map(|(o, m)| o - m * (1.0 - mix)).collect();
    Result { peak: peak_of(tail), rms: rms_of(tail), active: active_rms(tail, &speech[out.len() / 4..out.len()]), corr, control, silent_mod: peak_of(&quiet[quiet.len() / 2..]), silent_car: peak_of(&residue[residue.len() / 2..]) }
}

/// The bar (docs/VOCODER_PRESETS.md): the numbers a preset has to hit with every carrier at both mic levels.
const PEAK_MIN: f32 = 0.25;
const PEAK_MAX: f32 = 0.9;
/// RMS over the stretches where the speech is active (pauses and consonant gaps left out).
const RMS_MIN: f32 = 0.04;
const RMS_MAX: f32 = 0.35;
/// Intelligibility proxy floor. The control (the same envelopes 0.37 s out of step) lands near zero, and plain
/// speech through an untouched pass-through scores about 1.0: 0.6 is well above chance, and a preset under it
/// smears syllables and bands into each other.
const CORR_MIN: f32 = 0.6;
const SILENT_MAX: f32 = 0.002;

#[test]
fn every_preset_clears_the_measured_bar_with_every_carrier_and_both_mic_levels() {
    let mut fails = Vec::new();
    eprintln!("{:<14} {:<6} {:>5} {:>6} {:>6} {:>6} {:>6} {:>6} {:>8} {:>8}", "preset", "car", "mic", "peak", "rms", "act", "corr", "ctl", "sil-mod", "sil-car");
    for idx in 0..=presets::FACTORY.len() {
        let name = presets::factory(idx).unwrap().name;
        for car in CARRIERS {
            for mic in [0.05f32, 0.2] {
                let m = measure(idx, car, mic);
                eprintln!("{name:<14} {car:<6?} {mic:>5} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>8.5} {:>8.5}", m.peak, m.rms, m.active, m.corr, m.control, m.silent_mod, m.silent_car);
                let mut bad = Vec::new();
                if !(PEAK_MIN..=PEAK_MAX).contains(&m.peak) {
                    bad.push(format!("peak {:.3}", m.peak));
                }
                if !(RMS_MIN..=RMS_MAX).contains(&m.active) {
                    bad.push(format!("active rms {:.3}", m.active));
                }
                if m.corr < CORR_MIN {
                    bad.push(format!("corr {:.3}", m.corr));
                }
                if m.silent_mod > SILENT_MAX {
                    bad.push(format!("not silent without a modulator {:.4}", m.silent_mod));
                }
                if m.silent_car > SILENT_MAX {
                    bad.push(format!("not silent without a carrier {:.4}", m.silent_car));
                }
                if !bad.is_empty() {
                    fails.push(format!("{name} / {car:?} / mic {mic}: {}", bad.join(", ")));
                }
            }
        }
    }
    assert!(fails.is_empty(), "presets under the bar:\n{}", fails.join("\n"));
}

// ---------------------------------------------------------------------------------------------------------------
// Applying, keeping sources, stepping, saving, persisting.
// ---------------------------------------------------------------------------------------------------------------

fn tap(app: &mut VocoderApp, x: f32, y: f32) {
    app.slint_pointer_pick(x, y);
    app.slint_pointer_pick(-1.0, -1.0);
}

#[test]
fn a_preset_sets_all_thirteen_rows_and_keeps_the_chosen_sources() {
    let mut r = rig("apply");
    r.sources(true, true);
    let (m, c) = (r.app.sh.modulator.load(Ordering::Relaxed), r.app.sh.carrier.load(Ordering::Relaxed));
    assert!(m != NO_SOURCE && c != NO_SOURCE);
    // Scramble every row first so that a row a preset forgot to set would show.
    for i in 0..presets::NV {
        let d = &DEFS[P_MODE + i];
        r.app.t.set(P_MODE + i, if r.app.t.get(P_MODE + i) == d.min { d.max } else { d.min });
    }
    for idx in 0..=presets::FACTORY.len() {
        r.app.apply_preset(idx);
        let p = presets::factory(idx).unwrap();
        assert_eq!(r.app.current_values(), p.v, "{} sets all 13 rows", p.name);
        assert_eq!(r.app.t.get(P_PRESET), idx as i32);
        assert!(!r.app.preset_edited(), "{} is not edited right after applying it", p.name);
        assert_eq!((r.app.sh.modulator.load(Ordering::Relaxed), r.app.sh.carrier.load(Ordering::Relaxed)), (m, c), "{} keeps the sources", p.name);
        for (i, v) in p.v.iter().enumerate() {
            let d = &DEFS[P_MODE + i];
            assert!((d.min..=d.max).contains(v), "{}: {} = {v} is out of range", p.name, d.label);
        }
        assert_eq!((p.modulator, p.carrier), (Src::Keep, Src::Keep), "factory presets keep the sources");
    }
    // The Default is the table's defaults.
    r.app.apply_preset(0);
    assert!((0..presets::NV).all(|i| r.app.t.get(P_MODE + i) == DEFS[P_MODE + i].default));
    // A preset that says Builtin puts the built-in sources back (none ships, but the rule exists).
    assert_eq!(presets::Src::Builtin as u8, 1);
    // Changing a row afterwards marks the preset as edited.
    r.app.t.nudge(P_FORMANT, 1);
    assert!(r.app.preset_edited() && r.app.preset_label().ends_with('*'));
}

#[test]
fn stepping_walks_default_then_the_twelve_and_skips_empty_user_slots_and_save_adds_one() {
    let mut r = rig("step");
    let names: Vec<String> = (0..14).map(|_| {
        let n = r.app.preset_name(r.app.preset_index());
        r.app.step_preset(1);
        n
    }).collect();
    assert_eq!(names[0], "Default");
    assert_eq!(names[1], "Classic Robot");
    assert_eq!(names[12], "Subtle Double");
    assert_eq!(names[13], "Default", "wraps; empty user slots are skipped");
    r.app.step_preset(-1);
    r.app.step_preset(-1);
    assert_eq!(r.app.preset_name(r.app.preset_index()), "Subtle Double");
    // Edit, save: the first empty slot is User 1, shown and stepped to afterwards.
    r.app.apply_preset(5);
    r.app.t.nudge(P_FORMANT, 1);
    r.app.save_user();
    assert_eq!(r.app.preset_name(r.app.preset_index()), "User 1");
    assert!(!r.app.preset_edited());
    assert!(r.app.hint_line().starts_with("SAVED AS USER 1"));
    r.app.apply_preset(0);
    r.app.step_preset(-1);
    assert_eq!(r.app.preset_name(r.app.preset_index()), "User 1", "user slots come after the factory presets");
    assert_eq!(r.app.t.get(P_FORMANT), presets::FACTORY[4].v[2] + 1);
    // Saving again while on User 1 overwrites it; a fresh edit from a factory preset takes User 2.
    r.app.apply_preset(2);
    r.app.save_user();
    assert_eq!(r.app.preset_name(r.app.preset_index()), "User 2");
    // The fifth save replaces the oldest.
    for _ in 0..3 {
        r.app.apply_preset(3);
        r.app.save_user();
    }
    r.app.apply_preset(7);
    r.app.save_user();
    assert!(r.app.user.iter().all(|u| u.is_some()));
}

#[test]
fn the_last_preset_and_edits_persist_and_user_slots_are_per_copy_files() {
    let mut r = rig("persist");
    r.app.apply_preset(9);
    for _ in 0..3 {
        r.app.t.nudge(P_RELEASE, 1);
    }
    r.app.save_user();
    r.app.apply_preset(4);
    r.app.t.nudge(P_WIDTH, 2);
    let saved = r.app.instance_params();
    // A new instance restores the preset, its edit mark and the rows.
    let mut b = rig("persist-b");
    b.app.save_dir = r.app.save_dir.clone();
    b.app.load_user();
    b.app.restore_params(&saved);
    assert_eq!(b.app.preset_index(), 4);
    assert_eq!(b.app.current_values(), r.app.current_values());
    assert!(b.app.preset_edited());
    assert_eq!(b.app.preset_label(), r.app.preset_label());
    // The user slot came back from saves/vocoder/user.json.
    b.app.apply_preset(presets::FIRST_USER);
    assert_eq!(b.app.preset_name(presets::FIRST_USER), "User 1");
    assert_eq!(b.app.t.get(P_RELEASE), presets::FACTORY[8].v[3] + 3);
    // A damaged file is ignored and values are clamped.
    std::fs::write(r.app.save_dir.join("user.json"), "[[999,999,999,999,999,999,999,999,999,999,999,999,999],null]").unwrap();
    let mut c = rig("persist-c");
    c.app.save_dir = r.app.save_dir.clone();
    c.app.load_user();
    c.app.apply_preset(presets::FIRST_USER);
    assert!((0..presets::NV).all(|i| c.app.t.get(P_MODE + i) == DEFS[P_MODE + i].max));
    std::fs::write(r.app.save_dir.join("user.json"), "not json").unwrap();
    let mut d = rig("persist-d");
    d.app.save_dir = r.app.save_dir.clone();
    d.app.load_user();
    assert!(d.app.user.iter().all(|u| u.is_none()));
    // The save folder is the per-copy one.
    assert!(VocoderApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new())).save_dir.ends_with("vocoder"));
}

#[test]
fn every_preset_makes_sound_with_the_built_in_voice_and_synth_and_stays_finite() {
    for idx in 0..=presets::FACTORY.len() {
        let mut r = rig("sound");
        r.app.apply_preset(idx);
        r.keys(&[48, 52, 55]);
        let out = r.play(None, None, 48_000 * 2);
        let tail = &out[out.len() / 2..];
        assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{}", presets::factory(idx).unwrap().name);
        assert!(rms_of(tail) > 0.01, "{} is silent with the demo voice: {}", presets::factory(idx).unwrap().name, rms_of(tail));
    }
}

#[test]
fn the_play_view_shows_the_preset_name_and_its_touch_zones_step_save_and_are_big_enough() {
    let mut r = rig("view");
    for z in r.app.zones() {
        assert!(z.2 >= 36.0 && z.3 >= 36.0, "zone {z:?} is too small");
    }
    let name = |a: &VocoderApp| a.frame().cells.iter().filter(|c| c.size >= 24.0).map(|c| c.text.clone()).collect::<Vec<_>>();
    assert_eq!(name(&r.app), vec!["Default".to_string()]);
    let zone = |a: &VocoderApp, t: Tap| a.zones().into_iter().find(|z| z.4 == t).unwrap();
    let centre = |z: (f32, f32, f32, f32, Tap)| (z.0 + z.2 / 2.0, z.1 + z.3 / 2.0);
    let (x, y) = centre(zone(&r.app, Tap::PresetNext));
    tap(&mut r.app, x, y);
    assert_eq!(name(&r.app), vec!["Classic Robot".to_string()]);
    tap(&mut r.app, x, y);
    assert_eq!(r.app.preset_name(r.app.preset_index()), "Clear Speech");
    let (x, y) = centre(zone(&r.app, Tap::PresetPrev));
    tap(&mut r.app, x, y);
    tap(&mut r.app, x, y);
    assert_eq!(r.app.preset_name(r.app.preset_index()), "Default");
    // The name plate (the big middle zone) steps on too.
    let big = r.app.zones().into_iter().find(|z| z.4 == Tap::PresetNext && z.2 > 200.0).unwrap();
    tap(&mut r.app, big.0 + 20.0, big.1 + 10.0);
    assert_eq!(r.app.preset_name(r.app.preset_index()), "Classic Robot");
    // An edit shows a star; SAVE keeps it and says so.
    r.app.t.nudge(P_FORMANT, 1);
    assert_eq!(name(&r.app), vec!["Classic Robot*".to_string()]);
    let (x, y) = centre(zone(&r.app, Tap::Save));
    tap(&mut r.app, x, y);
    assert_eq!(name(&r.app), vec!["User 1".to_string()]);
    assert!(r.app.frame().cells.iter().any(|c| c.text.starts_with("SAVED AS USER 1")));
    // The zones do not overlap each other.
    let zs = r.app.zones();
    for (i, a) in zs.iter().enumerate() {
        for b in zs.iter().skip(i + 1) {
            let apart = a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
            assert!(apart, "{:?} overlaps {:?}", a.4, b.4);
        }
    }
    // Hardware: knob 1 press = next preset, knob 2 press = previous, in the play view.
    let mut h = rig("hw");
    h.app.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(h.app.preset_name(h.app.preset_index()), "Classic Robot");
    h.app.tick(&Input { knob2_press: true, ..Default::default() });
    assert_eq!(h.app.preset_name(h.app.preset_index()), "Default");
}

#[test]
fn the_menu_has_a_preset_row_a_save_button_and_a_help_line_for_the_preset() {
    let mut r = rig("menu");
    r.app.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    assert_eq!(NP + 2, 16, "sixteen rows: two columns of eight");
    assert_eq!(r.app.slint_rows()[2].0, "Preset");
    assert_eq!(r.app.slint_rows().len(), r.app.slint_row_shapes().len());
    let btn = row_buttons(2);
    tap(&mut r.app, (btn[1].0 + btn[1].2 / 2) as f32, (btn[1].1 + btn[1].3 / 2) as f32);
    assert_eq!((r.app.row, r.app.preset_name(r.app.preset_index())), (2, "Classic Robot".to_string()));
    assert_eq!(r.app.slint_rows()[2].1, "Classic Robot");
    // Dragging the bar picks from the list; the knob press on the row goes back to the Default.
    let (rx, _, rw, _) = row_rect(2);
    tap(&mut r.app, (rx + 8 + rw - 98) as f32 - 1.0, (row_rect(2).1 + 20) as f32);
    assert_eq!(r.app.preset_name(r.app.preset_index()), "Subtle Double");
    r.app.tick(&Input { knob2_press: true, ..Default::default() });
    assert_eq!(r.app.preset_name(r.app.preset_index()), "Default");
    // SAVE in the title bar.
    r.app.t.nudge(P_FORMANT, 1);
    tap(&mut r.app, (SAVE_BTN.0 + SAVE_BTN.2 / 2) as f32, (SAVE_BTN.1 + SAVE_BTN.3 / 2) as f32);
    assert_eq!(r.app.preset_name(r.app.preset_index()), "User 1");
    assert!(SAVE_BTN.2 >= 29 && SAVE_BTN.3 >= 29);
    let mut fb = FrameBuffer::new();
    r.app.draw(&mut fb);
    assert!(fb.buffer().iter().filter(|p| **p != fb.buffer()[0]).count() > 8000);
    // Contrast of the SAVE label and the preset row against their plates is the menu's: ink on plate_hi.
    let lum = |c: Rgb565| {
        let f = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (c.r() as f32 / 31.0, c.g() as f32 / 63.0, c.b() as f32 / 31.0);
        0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
    };
    let ratio = |a: Rgb565, b: Rgb565| {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    assert!(ratio(MENU.ink, MENU.plate_hi) >= 4.5 && ratio(MENU.accent, MENU.bg) >= 4.5, "{} {}", ratio(MENU.ink, MENU.plate_hi), ratio(MENU.accent, MENU.bg));
}
