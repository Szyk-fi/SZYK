//! Skyveil's preset tests. Everything is measured on the rendered audio (the whole app, through its audio processor) or
//! on the app's own state. NOTHING WAS HEARD BY EAR: "distinct" here means the measured features below differ by more
//! than a stated amount, which is not the same as sounding different to a listener.
//!
//! The features of a preset, taken over the steady part of 36 s of sound (12 s to 36 s; the fade-in takes 6 s):
//! spectral centroid, brightness range (how far the centroid of 2 s pieces moves, in octaves), stereo RMS in dB, modulation
//! depth (the standard deviation of the 50 ms RMS in dB), stereo width (side energy over side plus mid energy) and the
//! share of the energy below 250 Hz. The two Night presets are measured over their first 36 s, that is, in the quiet arc.

use super::*;
use crate::app::{App, Input, Param, SlintExtra};
use crate::audio::AudioProcessor;
use crate::audio_bus::AudioBus;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::presets::features::analyse;
use std::sync::{Arc, OnceLock};

const SR: f32 = 48_000.0;
const FRAMES: usize = 512;
/// Seconds rendered per preset, and where the measured window starts.
const SECS: f32 = 36.0;
const FROM: f32 = 12.0;

/// Loudness: every preset's steady RMS lies inside this many dB of every other (max minus min).
const LOUDNESS_TOL_DB: f32 = 4.0;
/// Distinctness: the smallest allowed distance between two presets in the scaled feature space of `scaled`.
const MIN_DISTANCE: f32 = 1.0;
/// No click: the largest step between two samples in the first second after a switch is at most this many times the
/// largest step of the two seconds before it, plus `CLICK_FLOOR`.
const CLICK_RATIO: f32 = 2.0;
const CLICK_FLOOR: f32 = 0.01;

fn new() -> (SkyveilApp, Box<dyn AudioProcessor>) {
    let mut a = SkyveilApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()));
    let p = a.audio_processor().unwrap();
    (a, p)
}

fn saved(p: &GPreset) -> Vec<Param> {
    p.values.iter().map(|(l, n)| Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect()
}

/// The bank the tests use: the compiled one, or (to tune levels without a rebuild) the file named by `SKYPRE_BANK`.
fn bank() -> Vec<GPreset> {
    match std::env::var("SKYPRE_BANK") {
        Ok(path) => Bank::parse(&std::fs::read_to_string(path).unwrap()).unwrap().presets,
        Err(_) => presets().to_vec(),
    }
}

fn pad() -> Input {
    Input { grid: std::array::from_fn(|k| k == 12), ..Default::default() }
}

fn blocks(p: &mut Box<dyn AudioProcessor>, secs: f32) -> Vec<f32> {
    let n = (secs * SR) as usize / FRAMES;
    let mut out = Vec::with_capacity(n * FRAMES * 2);
    let mut buf = vec![0.0f32; FRAMES * 2];
    for _ in 0..n {
        p.process(&mut buf, 2, SR);
        out.extend_from_slice(&buf);
    }
    out
}

/// A fresh app with preset `idx` of `bank` restored (the way a saved patch or the sheet sets it), started by a pad.
fn started(bank: &[GPreset], idx: usize) -> (SkyveilApp, Box<dyn AudioProcessor>) {
    let (mut a, p) = new();
    a.restore_params(&saved(&bank[idx]));
    a.tick(&Input::default());
    a.tick(&pad());
    a.tick(&Input::default());
    (a, p)
}

#[derive(Clone, Copy, Debug)]
struct Feat {
    rms_db: f32,
    centroid: f32,
    /// Octaves between the highest and the lowest 2 s centroid.
    bright: f32,
    /// Standard deviation of the 50 ms RMS, dB.
    modulation: f32,
    /// Side energy over mid energy in dB (-40 is mono).
    width_db: f32,
    /// Energy below 250 Hz over the energy above it, dB.
    low_db: f32,
}

fn features(x: &[f32]) -> Feat {
    let frames = x.len() / 2;
    let (mut e, mut s, mut m) = (0.0f64, 0.0f64, 0.0f64);
    let mut mono = Vec::with_capacity(frames);
    for f in x.chunks(2) {
        let (l, r) = (f[0] as f64, f[1] as f64);
        e += 0.5 * (l * l + r * r);
        s += (0.5 * (l - r)).powi(2);
        m += (0.5 * (l + r)).powi(2);
        mono.push((0.5 * (l + r)) as f32);
    }
    let rms = (e / frames as f64).sqrt() as f32;
    let all = analyse(&mono, SR);
    let cents: Vec<f32> = mono.chunks(2 * SR as usize).filter(|c| c.len() == 2 * SR as usize).map(|c| analyse(c, SR).centroid.max(40.0)).collect();
    let bright = (cents.iter().cloned().fold(0.0f32, f32::max) / cents.iter().cloned().fold(f32::MAX, f32::min)).log2();
    let win = (0.05 * SR) as usize;
    let env: Vec<f32> = x.chunks(2 * win).filter(|c| c.len() == 2 * win).map(|c| 20.0 * ((c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt() + 1.0e-9).log10()).collect();
    let mean = env.iter().sum::<f32>() / env.len() as f32;
    let modulation = (env.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / env.len() as f32).sqrt();
    let low = all.low_ratio;
    Feat {
        rms_db: 20.0 * (rms + 1.0e-9).log10(),
        centroid: all.centroid,
        bright,
        modulation,
        width_db: (10.0 * ((s + 1.0e-9) / (m + 1.0e-9)).log10() as f32).clamp(-40.0, 10.0),
        low_db: 10.0 * ((low + 1.0e-6) / (1.0 - low + 1.0e-6)).log10(),
    }
}

/// The feature space in which distances are taken: about one unit is a difference a player would not call the same
/// (half an octave of centroid, a quarter of an octave of brightness range, 3 dB of loudness, 1.5 dB of modulation, 8 dB
/// of side-to-mid ratio, 6 dB of low-band to the rest).
fn scaled(f: &Feat) -> [f32; 6] {
    [f.centroid.max(40.0).log2() / 0.5, f.bright / 0.25, f.rms_db / 3.0, f.modulation / 1.5, f.width_db / 8.0, f.low_db / 6.0]
}

fn dist(a: &Feat, b: &Feat) -> f32 {
    scaled(a).iter().zip(scaled(b).iter()).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt()
}

/// The same without the loudness term (the presets are loudness-matched, so loudness is not what tells them apart).
fn dist_shape(a: &Feat, b: &Feat) -> f32 {
    let (x, y) = (scaled(a), scaled(b));
    (0..6).filter(|i| *i != 2).map(|i| (x[i] - y[i]).powi(2)).sum::<f32>().sqrt()
}

struct Run {
    feat: Feat,
    first_peak: f32,
    peak: f32,
    finite: bool,
}

fn render_one(bank: &[GPreset], idx: usize) -> Run {
    let (_a, mut p) = started(bank, idx);
    let x = blocks(&mut p, SECS);
    let first = &x[..(0.38 * SR) as usize * 2];
    Run {
        feat: features(&x[(FROM * SR) as usize * 2..]),
        first_peak: first.iter().fold(0.0f32, |m, v| m.max(v.abs())),
        peak: x.iter().fold(0.0f32, |m, v| m.max(v.abs())),
        finite: x.iter().all(|v| v.is_finite()),
    }
}

/// All twenty rendered once (the tests share it).
fn renders() -> &'static Vec<Run> {
    static R: OnceLock<Vec<Run>> = OnceLock::new();
    R.get_or_init(|| {
        let b = bank();
        (0..b.len()).map(|i| render_one(&b, i)).collect()
    })
}

// ---------------------------------------------------------------------------------------------------------------
// The list.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_factory_list_is_twenty_unique_short_original_names_with_a_line_each() {
    let b = presets();
    assert_eq!(b.len(), N_PRESETS, "exactly 20 factory presets");
    let mut seen = std::collections::BTreeSet::new();
    let cats = Bank::parse(include_str!("../../../assets/presets/skyveil.json")).unwrap().categories;
    for p in b {
        assert!(seen.insert(p.name.to_lowercase()), "duplicate name {}", p.name);
        assert!(p.name.chars().count() <= 14, "{}: the name must fit the panel (14 characters)", p.name);
        assert!(p.name.chars().all(|c| c.is_ascii_alphabetic() || c == ' '), "{}: letters and spaces only", p.name);
        assert!((12..=60).contains(&p.purpose.chars().count()), "{}: one line of 12 to 60 characters ({})", p.name, p.purpose.chars().count());
        assert!(cats.contains(&p.category) && !p.character.is_empty());
        let words = format!("{} {} {} {}", p.name, p.category, p.character, p.purpose);
        assert!(!crate::glass_controls_audit::names_a_knob(&words), "{}: names a knob", p.name);
        let low = words.to_lowercase();
        for banned in ["heard", "listened", "tested on", "hardware", "knob"] {
            assert!(!low.contains(banned), "{}: claims or names '{banned}'", p.name);
        }
    }
    // Every preset names all thirteen rows, with the same seed (a new seed is a new set of patches, which would step).
    for p in b {
        let labels: Vec<&str> = p.values.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels.len(), DEFS.len(), "{}: {labels:?}", p.name);
        for d in DEFS.iter() {
            assert!(labels.contains(&d.label), "{}: no {}", p.name, d.label);
        }
        let seed = p.values.iter().find(|(l, _)| l == "Seed").unwrap().1;
        assert!((1.0 + seed * 98.0 - 7.0).abs() < 0.01, "{}: seed {seed}", p.name);
    }
    assert_eq!(DEFS[P_PRESET].hi as usize + 1, N_PRESETS);
}

#[test]
fn the_first_preset_is_the_sky_the_app_opens_on() {
    let (a, _p) = new();
    let b = presets();
    for (l, n) in &b[0].values {
        let i = a.host.params.index(l).unwrap();
        let d = &DEFS[i];
        assert!((d.lo + n * (d.hi - d.lo) - d.default).abs() < 1.0e-3 * d.step.max(1.0), "{l}: the first preset differs from the default");
        assert_eq!(a.host.params.get(i), d.default);
    }
    assert!(!a.edited(), "a fresh app is on its first preset, unedited");
}

#[test]
fn the_names_ladder_has_the_territory_the_brief_asked_for() {
    let names: Vec<String> = presets().iter().map(|p| p.name.clone()).collect();
    for want in ["Calm Arc", "Slow Breath", "Glass Nave", "Deep Rumble", "Open Hymn", "Hung Cloud", "Cluster Storm", "Tone Shimmer", "Quarter Drift", "Harmonic Choir", "Breakup Storm", "Pulse Patches", "Ghost Veil", "Polar Night", "Midsummer Dusk", "Short Night", "Long Night", "Narrow Hum", "Wide Drift"] {
        assert!(names.iter().any(|n| n == want), "{want} is missing from {names:?}");
    }
    // The settings that give each its character, by value.
    let get = |name: &str, label: &str| -> f32 {
        let p = presets().iter().find(|p| p.name == name).unwrap();
        let n = p.values.iter().find(|(l, _)| l == label).unwrap().1;
        let d = &DEFS[a_index(label)];
        let raw = d.lo + n * (d.hi - d.lo);
        d.lo + ((raw - d.lo) / d.step).round() * d.step
    };
    assert_eq!(get("Narrow Hum", "Width"), 0.0, "mono");
    assert_eq!(get("Calm Arc", "Activity"), 0.5);
    assert_eq!(get("Calm Arc", "Pulse"), 0.0);
    assert_eq!(get("Breakup Storm", "Activity"), 8.5);
    assert_eq!(get("Pulse Patches", "Pulse"), 95.0);
    assert_eq!(get("Glass Nave", "Colour"), 90.0);
    assert_eq!(get("Deep Rumble", "Colour"), -100.0);
    assert_eq!(get("Quarter Drift", "Scale"), 7.0);
    assert_eq!(get("Harmonic Choir", "Scale"), 5.0);
    assert_eq!(get("Tone Shimmer", "Scale"), 6.0);
    assert_eq!(get("Cluster Storm", "Scale"), 4.0);
    assert_eq!(get("Open Hymn", "Scale"), 0.0);
    assert_eq!(get("Short Night", "Night"), 2.0, "auto 3 min");
    assert_eq!(get("Long Night", "Night"), 4.0, "auto 30 min");
}

fn a_index(label: &str) -> usize {
    DEFS.iter().position(|d| d.label == label).unwrap()
}

// ---------------------------------------------------------------------------------------------------------------
// Loading and saving.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn loading_a_preset_gives_exactly_its_stored_values() {
    let (mut a, _p) = new();
    for (i, p) in presets().iter().enumerate() {
        // The way the player does it: the Preset row, one step at a time from the first.
        a.params().set(P_PRESET, i as f32);
        a.tick(&Input::default());
        for (l, n) in &p.values {
            let j = a.host.params.index(l).unwrap();
            let d = &DEFS[j];
            let raw = d.lo + n * (d.hi - d.lo);
            let snapped = (d.lo + ((raw - d.lo) / d.step).round() * d.step).clamp(d.lo, d.hi);
            assert!((raw - snapped).abs() < 2.0e-3 * (d.hi - d.lo), "{} / {l}: the stored value {raw} is not on a step ({snapped})", p.name);
            assert_eq!(a.host.params.get(j), snapped, "{} / {l}", p.name);
        }
        assert_eq!(a.host.params.get(P_PRESET) as usize, i);
        assert!(!a.edited(), "{}: just loaded, not edited", p.name);
    }
}

#[test]
fn a_loaded_preset_saved_and_restored_is_the_same_sound() {
    for (i, p) in presets().iter().enumerate() {
        let (mut a, _pa) = new();
        a.params().set(P_PRESET, i as f32);
        a.tick(&Input::default());
        let saved = a.instance_params();
        assert!(saved.iter().all(|s| s.norm.is_some()));
        let (mut b, _pb) = new();
        b.restore_params(&saved);
        b.tick(&Input::default());
        for j in 0..DEFS.len() {
            assert_eq!(a.host.params.get(j), b.host.params.get(j), "{} / {}", p.name, DEFS[j].label);
        }
        assert!(!b.edited());
    }
    // An edit made after loading survives a save and a restore: the Preset row does not load over it.
    let (mut a, _p) = new();
    a.params().set(P_PRESET, 6.0);
    a.tick(&Input::default());
    a.params().set(P_ACTIVITY, 8.0);
    a.params().set(P_COLOUR, -70.0);
    assert!(a.edited());
    let saved = a.instance_params();
    let (mut b, _p2) = new();
    b.restore_params(&saved);
    b.tick(&Input::default());
    b.tick(&Input::default());
    assert_eq!(b.host.params.get(P_ACTIVITY), 8.0);
    assert_eq!(b.host.params.get(P_COLOUR), -70.0);
    assert_eq!(b.host.params.get(P_PRESET), 6.0);
    assert!(b.edited(), "and it still says it was edited");
}

#[test]
fn the_shells_preset_sheet_lists_and_loads_the_same_twenty() {
    use crate::presets::{store::Store, Session};
    let dir = std::env::temp_dir().join(format!("skyveil-sheet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (mut a, _p) = new();
    let mut s = Session::open_in("Skyveil", &mut a, Store::new(dir.clone())).expect("the sheet has a bank for Skyveil");
    let entries = s.entries(&mut a);
    assert_eq!(entries.len(), N_PRESETS);
    assert_eq!(entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), presets().iter().map(|p| p.name.as_str()).collect::<Vec<_>>());
    assert!(s.load(&mut a, 13));
    assert_eq!(a.host.params.get(P_PRESET), 13.0);
    assert_eq!(a.host.params.get(P_ACTIVITY), 8.5, "Breakup Storm");
    a.tick(&Input::default());
    assert_eq!(a.host.params.get(P_ACTIVITY), 8.5, "the next frame does not load the row's preset over what the sheet set");
    assert!(!a.edited());
    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------------------------------------------
// The sound.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn every_preset_sounds_after_its_first_action_is_finite_bounded_and_loudness_matched() {
    let r = renders();
    assert_eq!(r.len(), N_PRESETS);
    let b = presets();
    for (p, run) in b.iter().zip(r.iter()) {
        assert!(run.finite, "{}: a sample is not finite", p.name);
        assert!(run.peak <= 1.0, "{}: peak {} after the limiter", p.name, run.peak);
        assert!(run.first_peak >= 0.002, "{}: silent in the first 0.38 s after the first pad (peak {})", p.name, run.first_peak);
        assert!(run.feat.rms_db > -40.0, "{}: steady RMS {:.1} dB is nearly silent", p.name, run.feat.rms_db);
        assert!(run.peak > 0.02, "{}: peak {}", p.name, run.peak);
    }
    let lo = r.iter().map(|x| x.feat.rms_db).fold(f32::MAX, f32::min);
    let hi = r.iter().map(|x| x.feat.rms_db).fold(f32::MIN, f32::max);
    eprintln!("steady stereo RMS {lo:.2} to {hi:.2} dB, spread {:.2} dB (limit {LOUDNESS_TOL_DB}); quietest first-0.38 s peak {:.4}", hi - lo, r.iter().map(|x| x.first_peak).fold(f32::MAX, f32::min));
    assert!(hi - lo <= LOUDNESS_TOL_DB, "steady RMS spans {:.2} dB ({lo:.2} to {hi:.2}); the limit is {LOUDNESS_TOL_DB}", hi - lo);
}

#[test]
fn no_two_presets_are_near_duplicates_in_the_measured_features() {
    let r = renders();
    let b = presets();
    let mut worst = (f32::MAX, 0, 0);
    for i in 0..r.len() {
        for j in i + 1..r.len() {
            let d = dist(&r[i].feat, &r[j].feat);
            if d < worst.0 {
                worst = (d, i, j);
            }
            assert!(d >= MIN_DISTANCE, "{} and {} are only {d:.2} apart (the minimum is {MIN_DISTANCE}): {:?} / {:?}", b[i].name, b[j].name, r[i].feat, r[j].feat);
        }
    }
    eprintln!("closest pair: {} and {} at {:.2} (minimum {MIN_DISTANCE})", b[worst.1].name, b[worst.2].name, worst.0);
}

/// Prints the table the presets were tuned from: `SKYPRE_BANK=assets/presets/skyveil.json cargo test --release --lib
/// skyveil::preset_tests::calibrate -- --ignored --nocapture`.
#[test]
#[ignore]
fn calibrate() {
    let r = renders();
    let b = bank();
    let target: f32 = std::env::var("SKYPRE_TARGET_DB").ok().and_then(|t| t.parse().ok()).unwrap_or(-28.3);
    println!("{:<15} {:>6} {:>7} {:>6} {:>6} {:>6} {:>6} {:>6} {:>7} {:>6} | nearest", "name", "rmsdB", "centr", "bright", "mod", "widdB", "lowdB", "peak", "first", "level");
    for (i, (p, x)) in b.iter().zip(r.iter()).enumerate() {
        let (mut nn, mut nd) = (0, f32::MAX);
        for (j, y) in r.iter().enumerate() {
            let d = dist_shape(&x.feat, &y.feat);
            if j != i && d < nd {
                nn = j;
                nd = d;
            }
        }
        let lvl = p.values.iter().find(|(l, _)| l == "Level").unwrap().1 * 150.0;
        let want = (lvl * 10f32.powf((target - x.feat.rms_db) / 20.0) / 5.0).round() * 5.0;
        println!("{:<15} {:>6.1} {:>7.0} {:>6.2} {:>6.2} {:>6.2} {:>6.2} {:>6.2} {:>7.3} {:>4.0}->{:<4.0} | {} {:.2}", p.name, x.feat.rms_db, x.feat.centroid, x.feat.bright, x.feat.modulation, x.feat.width_db, x.feat.low_db, x.peak, x.first_peak, lvl, want, b[nn].name, nd);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Switching.
// ---------------------------------------------------------------------------------------------------------------

fn max_step(x: &[f32]) -> f32 {
    let mut m = 0.0f32;
    for ch in 0..2 {
        let mut prev = x[ch];
        for f in x.chunks(2).skip(1) {
            m = m.max((f[ch] - prev).abs());
            prev = f[ch];
        }
    }
    m
}

#[test]
fn switching_presets_does_not_click_and_the_sound_glides() {
    let (mut a, mut p) = started(presets(), 0);
    a.tick(&Input { navigation_steps: -1, ..Default::default() });
    assert_eq!(a.slint_selected(), P_PRESET);
    blocks(&mut p, 8.0);
    let mut worst = (0.0f32, 0usize, 0.0f32, 0.0f32);
    let mut base = max_step(&blocks(&mut p, 2.0));
    for i in 1..N_PRESETS {
        // The Preset row, one step to the right, the way the D-pad does it.
        a.tick(&Input { nav_x: 1, knob2: 1, ..Default::default() });
        assert_eq!(a.host.params.get(P_PRESET) as usize, i);
        let after = blocks(&mut p, 1.0);
        let step = max_step(&after);
        let bound = CLICK_RATIO * base + CLICK_FLOOR;
        assert!(step <= bound, "switching to {}: largest step {step:.4} against the {bound:.4} allowed (before it {base:.4})", presets()[i].name);
        if step / bound > worst.0 {
            worst = (step / bound, i, step, bound);
        }
        // Two more seconds to settle, which is also the baseline for the next switch.
        blocks(&mut p, 1.0);
        base = max_step(&blocks(&mut p, 2.0));
    }
    eprintln!("closest to the click bound: switching to {} at {:.0} % of it ({:.4} of {:.4})", presets()[worst.1].name, worst.0 * 100.0, worst.2, worst.3);
}

#[test]
fn a_jump_of_every_slow_dial_is_a_glide_not_a_step() {
    // The engine alone: a steady sky, then width, colour, drift, pulse, level, sky mode and the scale all change at once.
    let mut s = engine::Sky::new(SR, 7);
    s.fade_in = 0.5;
    s.d.width = 0.0;
    s.d.colour = -1.0;
    s.d.sky = 0;
    s.d.level = 0.5;
    s.start();
    let mut buf = vec![0.0f32; FRAMES * 2];
    let mut run = |s: &mut engine::Sky, secs: f32| -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..((secs * SR) as usize / FRAMES) {
            s.render(&mut buf, 2);
            out.extend_from_slice(&buf);
        }
        out
    };
    run(&mut s, 6.0);
    let before = max_step(&run(&mut s, 2.0));
    s.d.width = 1.0;
    s.d.colour = 1.0;
    s.d.drift = 1.0;
    s.d.pulse = 1.0;
    s.d.level = 1.5;
    s.d.sky = 2;
    s.d.scale = 6;
    let first = run(&mut s, 0.05);
    let rest = run(&mut s, 3.0);
    // Within 50 ms of the jump the stereo image has barely opened: width still near zero.
    let w_first = features_width(&first);
    let w_end = features_width(&run(&mut s, 3.0));
    assert!(w_first < 0.3 * w_end, "the width opened at once: {w_first} against {w_end} at the end");
    let step = max_step(&first).max(max_step(&rest));
    assert!(step <= CLICK_RATIO * before.max(max_step(&run(&mut s, 1.0))) * 2.0 + CLICK_FLOOR, "a step of {step} after the jump (before {before})");
}

fn features_width(x: &[f32]) -> f32 {
    let (mut s, mut m) = (0.0f64, 0.0f64);
    for f in x.chunks(2) {
        s += (0.5 * (f[0] - f[1]) as f64).powi(2);
        m += (0.5 * (f[0] + f[1]) as f64).powi(2);
    }
    (s / (s + m + 1.0e-12)) as f32
}

// ---------------------------------------------------------------------------------------------------------------
// The D-pad, the panel and the text.
// ---------------------------------------------------------------------------------------------------------------

fn dpad(steps: i32, change: i32) -> Input {
    Input { navigation_steps: steps, nav_x: change, knob2: change, ..Default::default() }
}

fn szyk(a: &mut SkyveilApp) -> crate::app::SzykExtra {
    match a.slint_extra() {
        SlintExtra::Szyk(x) => x,
        _ => panic!("the panel"),
    }
}

#[test]
fn up_from_activity_reaches_the_preset_row_and_left_right_walk_the_twenty() {
    let (mut a, _p) = new();
    a.on_enter();
    a.tick(&Input::default());
    assert_eq!(a.slint_selected(), P_ACTIVITY);
    a.tick(&dpad(-1, 0));
    assert_eq!(a.slint_selected(), P_PRESET, "one step up from Activity is the Preset row");
    for i in 0..N_PRESETS {
        let x = szyk(&mut a);
        let name = presets()[i].name.to_uppercase();
        assert!(x.labels[4].starts_with(&format!("PRESET {}/{}", i + 1, N_PRESETS)) && x.labels[4].contains(&name), "{:?}", x.labels[4]);
        assert_eq!(x.labels[5], presets()[i].purpose);
        assert!(!x.labels[4].ends_with('*'));
        let lit: Vec<&crate::app::SzykDial> = x.dials.iter().filter(|d| d.lit).collect();
        assert_eq!(lit.len(), 1);
        assert_eq!((lit[0].setting.as_str(), lit[0].value.as_str()), ("Preset", name.as_str()), "the lit card is the Preset card, with the name");
        assert_eq!(x.dials.len(), 4);
        // The settings are the preset's.
        assert_eq!(a.host.params.text(P_PRESET), name);
        a.tick(&dpad(0, 1));
    }
    assert_eq!(a.host.params.get(P_PRESET), 19.0, "right at the last one stays on it");
    // SELECT goes back to the first, and sets its values even after something was moved.
    a.tick(&dpad(1, 0));
    assert_eq!(a.slint_selected(), P_ACTIVITY);
    a.tick(&dpad(0, 6));
    assert_ne!(a.host.params.get(P_ACTIVITY), 2.5);
    a.tick(&dpad(-1, 0));
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(a.host.params.get(P_PRESET), 0.0);
    assert_eq!(a.host.params.get(P_ACTIVITY), 2.5, "SELECT is the first preset, which is the default sky");
    // A second SELECT with the row already there, after an edit, still puts the first preset back.
    a.params().set(P_DRIFT, 100.0);
    assert!(a.edited() && szyk(&mut a).labels[4].ends_with('*'), "an edit marks the name with a star");
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(a.host.params.get(P_DRIFT), 40.0);
    assert!(!a.edited());
}

#[test]
fn the_pads_l1_and_the_other_rows_work_as_before_with_the_preset_row_picked() {
    let (mut a, mut p) = new();
    a.on_enter();
    a.tick(&dpad(-1, 0));
    assert_eq!(a.slint_selected(), P_PRESET);
    a.tick(&pad());
    a.tick(&Input::default());
    assert!(a.running() == Some(true), "a pad starts the sky whatever row is picked");
    let out = blocks(&mut p, 1.0);
    assert!(out.iter().any(|v| v.abs() > 0.001));
    // L1 with right moves Activity, not the Preset row.
    a.tick(&Input { shoulders: [true, false], nav_x: 1, knob2: 1, ..Default::default() });
    assert_eq!(a.host.params.get(P_PRESET), 0.0);
    assert_eq!(a.host.params.get(P_ACTIVITY), 3.0);
    // The menu lists the row last, with the name.
    a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
    let rows = a.slint_rows();
    assert_eq!(rows.len(), 13);
    assert_eq!((rows[12].0.as_str(), rows[12].1.as_str()), ("Preset", "FIRST LIGHT"));
}

#[test]
fn every_text_the_presets_add_is_free_of_knob_wording_and_the_panel_text_is_at_least_14_px() {
    let (mut a, _p) = new();
    a.on_enter();
    a.tick(&Input::default());
    let mut seen: Vec<String> = Vec::new();
    for i in 0..N_PRESETS {
        a.params().set(P_PRESET, i as f32);
        a.tick(&Input::default());
        for menu in [false, true] {
            if menu != a.host.menu {
                a.tick(&Input { shoulder_press: [false, true], ..Default::default() });
            }
            if !menu {
                let x = szyk(&mut a);
                seen.extend(x.labels.clone());
                seen.push(x.hint.clone());
                for d in &x.dials {
                    seen.extend([d.label.clone(), d.setting.clone(), d.value.clone()]);
                }
            }
            seen.extend(a.slint_rows().into_iter().flat_map(|(l, v, _)| [l, v]));
            seen.push(a.hint());
        }
    }
    for t in &seen {
        assert!(!crate::glass_controls_audit::names_a_knob(t), "{t:?} names a knob");
    }
    // The glass rules for the panel: the two preset lines are drawn at 16 and 14 px.
    let slint = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/slint_common/flavour_glass_scene.slint")).unwrap();
    for (label, min) in [("labels[4]", 16.0), ("labels[5]", 14.0)] {
        let line = slint.lines().find(|l| l.contains(label)).unwrap_or_else(|| panic!("no text shows {label}"));
        let px: f32 = line.split("font-size: ").nth(1).and_then(|r| r.split("px").next()).and_then(|n| n.trim().parse().ok()).unwrap();
        assert!(px >= min, "{label} is drawn at {px} px");
    }
    // Hit zones: the Preset row is an ordinary card of the panel (the same four-card column as every setting, each a
    // quarter of the well's height, 88 px at 800 x 480 per the stills) and a row of the menu.
    assert!(slint.contains("labels[4]"));
}
