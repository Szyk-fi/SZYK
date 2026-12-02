//! Monsoon's kit tests. Everything is measured on the rendered audio (the whole app, through its audio processor) or on
//! the app's own state. NOTHING WAS HEARD BY EAR: "distinct" here means the measured features below differ by more than
//! a stated amount, which is not the same as sounding different to a listener.
//!
//! The features of a kit, taken over 30 s of sound (10 s to 40 s of a 40 s render, with the same two lightning strikes
//! at 4 s and 20 s in every kit): the spectral centroid, the onset density (onsets a second), the share of the energy below
//! 250 Hz, the rhythmic regularity (the strongest peak of the autocorrelation of the 10 ms onset strength between 0.1 s
//! and 2 s: a random rain has none, a groove has a clear one) and the thunder level (the loudest 2 s of the band below
//! 150 Hz in the 8 s after a strike, in dB). The loudness is the stereo RMS in dB and is matched, not told apart.

use super::*;
use crate::app::{Input, Param};
use crate::presets::features::analyse;
use std::sync::OnceLock;

const SR: f32 = 48_000.0;
const FRAMES: usize = 512;
const SECS: f32 = 40.0;
const FROM: f32 = 10.0;
/// Loudness: every kit's steady RMS lies inside this many dB of every other (max minus min).
const LOUDNESS_TOL_DB: f32 = 4.0;
/// Distinctness: the smallest allowed distance between two kits in the scaled feature space of `scaled` (loudness left out).
const MIN_DISTANCE: f32 = 1.0;
/// No click: the largest step between two samples in the 1.5 s after a switch is at most this many times the larger of the
/// two kits' own largest steps, plus `CLICK_FLOOR`.
const CLICK_RATIO: f32 = 1.6;
const CLICK_FLOOR: f32 = 0.01;

fn clock() -> Arc<Clock> {
    let c = Arc::new(Clock::new());
    c.set_bpm(110.0);
    c
}

fn new() -> (MonsoonApp, Box<dyn AudioProcessor>) {
    let mut a = MonsoonApp::seeded(clock(), Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), 777).without_slide();
    let p = a.audio_processor().unwrap();
    (a, p)
}

fn saved(p: &GPreset) -> Vec<Param> {
    p.values.iter().map(|(l, n)| Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect()
}

/// The bank the tests use: the compiled one, or (to try kits without a rebuild) the file named by `MONPRE_BANK`.
fn bank() -> Vec<GPreset> {
    match std::env::var("MONPRE_BANK") {
        Ok(path) => Bank::parse(&std::fs::read_to_string(path).unwrap()).unwrap().presets,
        Err(_) => presets().to_vec(),
    }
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

fn click() -> Input {
    Input { stick_click: true, ..Default::default() }
}

/// A fresh app with kit `idx` of `bank` restored (the way a saved patch or the sheet sets it), and raining.
fn started(bank: &[GPreset], idx: usize) -> (MonsoonApp, Box<dyn AudioProcessor>) {
    let (mut a, p) = new();
    a.restore_params(&saved(&bank[idx]));
    a.tick(&Input::default());
    a.toggle_running();
    a.tick(&Input::default());
    (a, p)
}

#[derive(Clone, Copy, Debug)]
struct Feat {
    rms_db: f32,
    centroid: f32,
    onsets: f32,
    low_db: f32,
    regularity: f32,
    thunder_db: f32,
}

fn lowband(x: &[f32]) -> Vec<f32> {
    let k = 1.0 - (-std::f32::consts::TAU * 150.0 / SR).exp();
    let (mut a, mut b) = (0.0f32, 0.0f32);
    x.iter().map(|v| { a += (v - a) * k; b += (a - b) * k; b }).collect()
}

fn rms_db(x: &[f32]) -> f32 {
    20.0 * ((x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt() + 1.0e-9).log10()
}

/// The strongest autocorrelation of the onset strength between 0.1 s and 2 s (0 for no rhythm, towards 1 for a steady one).
fn regularity(mono: &[f32]) -> f32 {
    let hop = (0.01 * SR) as usize;
    let env: Vec<f32> = mono.chunks(hop).filter(|c| c.len() == hop).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / hop as f32).sqrt()).collect();
    let onset: Vec<f32> = env.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    let mean = onset.iter().sum::<f32>() / onset.len() as f32;
    let var: f32 = onset.iter().map(|v| (v - mean).powi(2)).sum();
    if var <= 1.0e-12 {
        return 0.0;
    }
    (10..=200).map(|lag| onset.iter().zip(&onset[lag..]).map(|(a, b)| (a - mean) * (b - mean)).sum::<f32>() / var).fold(0.0, f32::max)
}

fn features(x: &[f32], low: &[f32]) -> Feat {
    let mono: Vec<f32> = x.chunks(2).map(|f| 0.5 * (f[0] + f[1])).collect();
    let from = (FROM * SR) as usize;
    let win = &mono[from..];
    let a = analyse(win, SR);
    // The thunder: the loudest 2 s of the low band in the 8 s after each strike.
    let two = (2.0 * SR) as usize;
    let after = |t: f32| (0..24).map(|k| { let s = ((t + k as f32 * 0.25) * SR) as usize; rms_db(&low[s..s + two]) }).fold(-200.0, f32::max);
    Feat {
        rms_db: rms_db(&x[from * 2..]),
        centroid: a.centroid,
        onsets: a.onsets,
        low_db: 10.0 * ((a.low_ratio + 1.0e-6) / (1.0 - a.low_ratio + 1.0e-6)).log10(),
        regularity: regularity(win),
        thunder_db: after(4.0).max(after(20.0)),
    }
}

/// Where distances are taken: about one unit is a difference a player would not call the same (half an octave of centroid,
/// a doubling of the onset density, 6 dB of low share, 0.12 of regularity, 5 dB of thunder).
fn scaled(f: &Feat) -> [f32; 5] {
    [f.centroid.max(40.0).log2() / 0.5, (1.0 + f.onsets).log2() / 1.0, f.low_db / 6.0, f.regularity / 0.12, f.thunder_db / 5.0]
}

fn dist(a: &Feat, b: &Feat) -> f32 {
    scaled(a).iter().zip(scaled(b).iter()).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt()
}

struct Run {
    feat: Feat,
    peak: f32,
    finite: bool,
    step: f32,
}

fn max_step(x: &[f32]) -> f32 {
    x.chunks(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

fn render_one(bank: &[GPreset], idx: usize) -> Run {
    let (mut a, mut p) = started(bank, idx);
    let mut x = blocks(&mut p, 4.0);
    a.tick(&click());
    x.extend(blocks(&mut p, 16.0));
    a.tick(&click());
    x.extend(blocks(&mut p, SECS - 20.0));
    let mono: Vec<f32> = x.chunks(2).map(|f| 0.5 * (f[0] + f[1])).collect();
    let low = lowband(&mono);
    Run { feat: features(&x, &low), peak: x.iter().fold(0.0f32, |m, v| m.max(v.abs())), finite: x.iter().all(|v| v.is_finite()), step: max_step(&x[(FROM * SR) as usize * 2..]) }
}

/// All twenty rendered once (the tests share it).
fn renders() -> &'static Vec<Run> {
    static R: OnceLock<Vec<Run>> = OnceLock::new();
    R.get_or_init(|| {
        let b = bank();
        (0..b.len()).map(|i| render_one(&b, i)).collect()
    })
}

fn index(name: &str) -> usize {
    presets().iter().position(|p| p.name == name).unwrap_or_else(|| panic!("no kit {name}"))
}

// ---------------------------------------------------------------------------------------------------------------
// The list.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_factory_list_is_twenty_unique_short_original_names_with_a_line_each() {
    let b = presets();
    assert_eq!(b.len(), N_PRESETS, "exactly 20 factory kits");
    let mut seen = std::collections::BTreeSet::new();
    let cats = Bank::parse(include_str!("../../../assets/presets/monsoon.json")).unwrap().categories;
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
    // Every kit names all twelve rows.
    for p in b {
        let labels: Vec<&str> = p.values.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels.len(), DEFS.len(), "{}: {labels:?}", p.name);
        for d in DEFS.iter() {
            assert!(labels.contains(&d.label), "{}: no {}", p.name, d.label);
        }
    }
    assert_eq!(DEFS[P_PRESET].hi as usize + 1, N_PRESETS);
    assert!(DEFS.len() <= 12, "no more than twelve rows");
}

#[test]
fn the_first_kit_is_the_sound_the_app_opens_on() {
    let (a, _p) = new();
    for (l, n) in &presets()[0].values {
        let i = a.host.params.index(l).unwrap();
        let d = &DEFS[i];
        assert!((d.lo + n * (d.hi - d.lo) - d.default).abs() < 1.0e-3 * d.step.max(1.0), "{l}: the first kit differs from the default");
        assert_eq!(a.host.params.get(i), d.default);
    }
    assert!(!a.edited(), "a fresh app is on its first kit, unedited");
}

#[test]
fn the_ladder_has_the_territory_the_brief_asked_for() {
    let names: Vec<String> = presets().iter().map(|p| p.name.clone()).collect();
    for want in ["Soft Mist", "Glass Chimes", "Garden After", "Sub Drops", "Drip Groove", "Swung Gutter", "Metal Roof", "Jungle Canopy", "Far Storm", "City Rain", "Frozen Drips", "Tin Cans", "Wooden Temple", "Music Box Rain", "Odd Weather", "Drone Downpour"] {
        assert!(names.iter().any(|n| n == want), "{want} is missing from {names:?}");
    }
    let get = |name: &str, label: &str| -> f32 {
        let p = presets().iter().find(|p| p.name == name).unwrap();
        let n = p.values.iter().find(|(l, _)| l == label).unwrap().1;
        let d = DEFS.iter().find(|d| d.label == label).unwrap();
        let raw = d.lo + n * (d.hi - d.lo);
        d.lo + ((raw - d.lo) / d.step).round() * d.step
    };
    assert_eq!(get("Sub Drops", "Surface"), 4.0, "sub surfaces");
    assert_eq!(get("Sub Drops", "Thunder"), 3.0, "a rumble");
    assert_eq!(get("Drip Groove", "Groove"), 1.0, "four on the floor");
    assert_eq!(get("Drip Groove", "Thunder"), 6.0, "thunder on the beat");
    assert_eq!(get("Swung Gutter", "Swing"), 70.0);
    assert_eq!(get("Metal Roof", "Surface"), 2.0);
    assert_eq!(get("Metal Roof", "Thunder"), 4.0, "a crack");
    assert_eq!(get("Far Storm", "Thunder"), 1.0, "distant");
    assert_eq!(get("Music Box Rain", "Surface"), 5.0);
    assert_eq!(get("Odd Weather", "Tuning"), 6.0);
    assert_eq!(get("Soft Mist", "Thunder"), 0.0, "no thunder");
}

// ---------------------------------------------------------------------------------------------------------------
// Loading and saving.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn loading_a_kit_gives_exactly_its_stored_values() {
    let (mut a, _p) = new();
    for (i, p) in presets().iter().enumerate() {
        // The way the player does it: the Preset row.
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
fn a_loaded_kit_saved_and_restored_is_the_same_sound_and_an_edit_survives() {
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
    let (mut a, _p) = new();
    a.params().set(P_PRESET, 6.0);
    a.tick(&Input::default());
    a.params().set(P_GROOVE, 3.0);
    a.params().set(P_SWING, 55.0);
    assert!(a.edited());
    let saved = a.instance_params();
    let (mut b, _p2) = new();
    b.restore_params(&saved);
    b.tick(&Input::default());
    b.tick(&Input::default());
    assert_eq!(b.host.params.get(P_GROOVE), 3.0);
    assert_eq!(b.host.params.get(P_SWING), 55.0);
    assert_eq!(b.host.params.get(P_PRESET), 6.0);
    assert!(b.edited(), "and it still says it was edited");
}

#[test]
fn the_shells_preset_sheet_lists_and_loads_the_same_twenty() {
    use crate::presets::{store::Store, Session};
    let dir = std::env::temp_dir().join(format!("monsoon-sheet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (mut a, _p) = new();
    let mut s = Session::open_in("Monsoon", &mut a, Store::new(dir.clone())).expect("the sheet has a bank for Monsoon");
    let entries = s.entries(&mut a);
    assert_eq!(entries.len(), N_PRESETS);
    assert_eq!(entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), presets().iter().map(|p| p.name.as_str()).collect::<Vec<_>>());
    assert!(s.load(&mut a, 12));
    assert_eq!(a.host.params.get(P_PRESET), 12.0);
    assert_eq!(a.host.params.get(P_SURFACE), 2.0, "Metal Roof");
    a.tick(&Input::default());
    assert_eq!(a.host.params.get(P_SURFACE), 2.0, "the next frame does not load the row's kit over what the sheet set");
    assert!(!a.edited());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_preset_row_steps_with_the_dpad_select_returns_to_the_first_and_the_panel_names_it() {
    let (mut a, _p) = new();
    // Up from Weather wraps through Root to the last row, Preset.
    a.tick(&Input { navigation_steps: -2, ..Default::default() });
    assert_eq!(a.slint_selected(), P_PRESET);
    for _ in 0..3 {
        a.tick(&Input { nav_x: 1, knob2: 1, ..Default::default() });
    }
    assert_eq!(a.host.params.get(P_PRESET), 3.0);
    assert_eq!(a.host.params.get(P_SURFACE), 3.0, "Garden After sits on wood");
    let SlintExtra::Szyk(x) = a.slint_extra() else { panic!("the panel") };
    assert!(x.labels[1].contains("KIT 4/20") && x.labels[2].contains("GARDEN AFTER") && !x.labels[3].is_empty(), "{:?}", x.labels);
    assert!(x.labels[4].contains("SURFACE WOOD"), "{:?}", x.labels);
    // An edit marks the name with a star.
    a.params().set(P_SWING, 45.0);
    let SlintExtra::Szyk(x) = a.slint_extra() else { panic!("the panel") };
    assert!(x.labels[2].ends_with('*'), "{:?}", x.labels);
    a.tick(&Input { knob1_press: true, ..Default::default() });
    assert_eq!(a.host.params.get(P_PRESET), 0.0);
    assert_eq!(a.host.params.get(P_SURFACE), 0.0);
}

// ---------------------------------------------------------------------------------------------------------------
// The sound.
// ---------------------------------------------------------------------------------------------------------------

#[test]
fn every_kit_is_finite_bounded_and_not_silent() {
    for (i, r) in renders().iter().enumerate() {
        let n = &presets()[i].name;
        assert!(r.finite, "{n}: not finite");
        assert!(r.peak <= 1.0, "{n}: peak {}", r.peak);
        assert!(r.peak > 0.02 && r.feat.rms_db > -60.0, "{n}: silent (peak {}, {} dB)", r.peak, r.feat.rms_db);
    }
}

/// Run this to read the table, and to tune `KIT_TRIM`: `cargo test --release --lib calibrate_trims -- --ignored --nocapture`.
#[test]
#[ignore]
fn calibrate_trims() {
    let rs = renders();
    let target = {
        let mut v: Vec<f32> = rs.iter().map(|r| r.feat.rms_db).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2]
    };
    println!("target {target:.2} dB");
    let mut trims = Vec::new();
    for (i, r) in rs.iter().enumerate() {
        let want = KIT_TRIM[i] * 10f32.powf((target - r.feat.rms_db) / 20.0);
        trims.push(format!("{want:.3}"));
        println!("{:>2} {:<15} rms {:6.2} dB  centroid {:7.0}  onsets {:5.1}  low {:6.1} dB  regularity {:5.2}  thunder {:6.1} dB  step {:.3}  -> trim {want:.3}", i, presets()[i].name, r.feat.rms_db, r.feat.centroid, r.feat.onsets, r.feat.low_db, r.feat.regularity, r.feat.thunder_db, r.step);
    }
    println!("KIT_TRIM = [{}]", trims.join(", "));
    let b = presets();
    let mut closest = (f32::MAX, 0, 0);
    for i in 0..b.len() {
        for j in i + 1..b.len() {
            let d = dist(&rs[i].feat, &rs[j].feat);
            if d < closest.0 {
                closest = (d, i, j);
            }
            if d < 1.6 {
                println!("close: {} / {} = {d:.2}", b[i].name, b[j].name);
            }
        }
    }
    println!("closest pair {:.2}: {} / {}", closest.0, b[closest.1].name, b[closest.2].name);
}

#[test]
fn the_twenty_kits_sit_at_about_the_same_loudness() {
    let db: Vec<f32> = renders().iter().map(|r| r.feat.rms_db).collect();
    let (lo, hi) = (db.iter().cloned().fold(f32::MAX, f32::min), db.iter().cloned().fold(f32::MIN, f32::max));
    assert!(hi - lo <= LOUDNESS_TOL_DB, "loudness spread {:.2} dB (limit {LOUDNESS_TOL_DB}): {db:?}", hi - lo);
}

#[test]
fn the_twenty_kits_are_pairwise_distinct_by_measured_features() {
    let rs = renders();
    let b = presets();
    let mut bad = Vec::new();
    for i in 0..rs.len() {
        for j in i + 1..rs.len() {
            let d = dist(&rs[i].feat, &rs[j].feat);
            if d < MIN_DISTANCE {
                bad.push(format!("{} / {}: {d:.2}", b[i].name, b[j].name));
            }
        }
    }
    assert!(bad.is_empty(), "kits closer than {MIN_DISTANCE} in the feature space: {bad:?}");
}

#[test]
fn the_kits_have_the_character_their_names_promise() {
    let rs = renders();
    let f = |n: &str| rs[index(n)].feat;
    // Deep and bassy against light and bright.
    assert!(f("Sub Drops").centroid * 2.0 < f("Glass Chimes").centroid, "sub {} chimes {}", f("Sub Drops").centroid, f("Glass Chimes").centroid);
    assert!(f("Sub Drops").low_db > f("Soft Mist").low_db + 6.0, "{} {}", f("Sub Drops").low_db, f("Soft Mist").low_db);
    // Rhythmic against random.
    assert!(f("Drip Groove").regularity > f("Soft Mist").regularity + 0.1, "{} {}", f("Drip Groove").regularity, f("Soft Mist").regularity);
    assert!(f("Drip Groove").regularity > f("Jungle Canopy").regularity + 0.1, "{} {}", f("Drip Groove").regularity, f("Jungle Canopy").regularity);
    // Thunder: the deep kits have more of it than the kits with none.
    assert!(f("Rolling Deep").thunder_db > f("Soft Mist").thunder_db + 3.0, "{} {}", f("Rolling Deep").thunder_db, f("Soft Mist").thunder_db);
    // Busy against hushed.
    assert!(f("Tin Cans").onsets > f("Soft Mist").onsets * 1.3, "{} {}", f("Tin Cans").onsets, f("Soft Mist").onsets);
}

#[test]
fn the_same_kit_and_seed_render_the_same_audio() {
    let b = presets();
    let go = || {
        let (mut a, mut p) = started(b, 8);
        let mut x = blocks(&mut p, 6.0);
        a.tick(&click());
        x.extend(blocks(&mut p, 6.0));
        x
    };
    assert_eq!(go(), go());
}

#[test]
fn switching_kits_does_not_click() {
    let rs = renders();
    let b = presets();
    let mut bad = Vec::new();
    let pairs: Vec<(usize, usize)> = (0..19).map(|i| (i, i + 1)).chain([(0, 13), (6, 2), (19, 1), (7, 12), (11, 16), (3, 18)]).collect();
    for (i, j) in pairs {
        let (mut a, mut p) = started(b, i);
        let _ = blocks(&mut p, 12.0);
        a.restore_params(&saved(&b[j]));
        a.tick(&Input::default());
        let after = blocks(&mut p, 1.5);
        let bound = CLICK_RATIO * rs[i].step.max(rs[j].step) + CLICK_FLOOR;
        let step = max_step(&after);
        if step > bound || !after.iter().all(|v| v.is_finite() && v.abs() <= 1.0) {
            bad.push(format!("{} -> {}: step {step:.3} over {bound:.3}", b[i].name, b[j].name));
        }
    }
    assert!(bad.is_empty(), "clicks on a switch: {bad:?}");
}
