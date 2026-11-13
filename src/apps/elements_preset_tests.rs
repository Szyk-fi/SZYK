//! The Elements factory bank (`assets/presets/elements.json`): every label is a real control, and every preset is played
//! through the real audio path (a note held, then released) and held to the acceptance harness (docs/PRESETS.md).
use super::*;
use crate::app::{App, Input, Param};
use crate::presets::bank::{Bank, GPreset};
use crate::presets::features::{self, Features, Limits, Sample};

const SR: f32 = 48_000.0;

fn app() -> ElementsApp {
    crate::test_rng::isolate();
    let modbus = ModBus::new();
    MiApp::new(Elements::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
}

fn bank() -> Bank {
    Bank::for_app("elements").expect("assets/presets/elements.json parses")
}

fn params_of(v: &[(String, f32)]) -> Vec<Param> {
    v.iter().map(|(l, n)| Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect()
}

/// What the preset sheet does on a tap: the bank's init, then the preset's own values.
fn load(a: &mut ElementsApp, b: &Bank, p: &GPreset) {
    a.restore_params(&params_of(&b.init));
    a.restore_params(&params_of(&p.values));
}

/// The preset as a full parameter vector (init under it).
fn full(b: &Bank, p: &GPreset) -> Vec<(String, f32)> {
    b.init.iter().map(|(l, v)| (l.clone(), p.values.iter().find(|(k, _)| k == l).map_or(*v, |(_, x)| *x))).collect()
}

const HELD_BLOCKS: usize = 188;
const TAIL_BLOCKS: usize = 560;

fn play(a: &mut ElementsApp, pad: usize) -> (Vec<f32>, usize) {
    let mut p = a.audio_processor().unwrap();
    let mut buf = vec![0.0f32; 512 * 2];
    let mut mono = Vec::new();
    a.tick(&Input { grid: std::array::from_fn(|i| i == pad), ..Default::default() });
    for _ in 0..HELD_BLOCKS {
        p.process(&mut buf, 2, SR);
        mono.extend(buf.chunks(2).map(|f| (f[0] + f[1]) * 0.5));
    }
    let held = mono.len();
    a.tick(&Input::default());
    for _ in 0..TAIL_BLOCKS {
        p.process(&mut buf, 2, SR);
        mono.extend(buf.chunks(2).map(|f| (f[0] + f[1]) * 0.5));
    }
    (mono, held)
}

fn sample_of(b: &Bank, p: &GPreset) -> Sample {
    let mut a = app();
    load(&mut a, b, p);
    let (mono, held) = play(&mut a, 12);
    Sample { name: p.name.clone(), category: p.category.clone(), mono, held }
}

#[test]
fn every_label_is_a_real_control_and_loads_exactly() {
    let b = bank();
    let names: Vec<&str> = SPECS.iter().map(|s| s.name).collect();
    assert_eq!(b.init.len(), names.len(), "the init names every control");
    for (l, _) in &b.init {
        assert!(names.contains(&l.as_str()), "init: unknown control '{l}'");
    }
    for p in &b.presets {
        for (l, _) in &p.values {
            assert!(names.contains(&l.as_str()), "{}: unknown control '{l}'", p.name);
        }
        let mut a = app();
        load(&mut a, &b, p);
        for (i, s) in SPECS.iter().enumerate() {
            let want = full(&b, p).iter().find(|(l, _)| l == s.name).map(|(_, v)| *v).unwrap();
            let got = a.m.controls.norm(i);
            assert!((got - want).abs() < 0.02, "{}: {} loaded as {got}, bank says {want}", p.name, s.name);
        }
    }
}

#[test]
fn the_bank_is_big_and_every_category_is_real() {
    let b = bank();
    assert!(b.presets.len() >= 100, "{} presets", b.presets.len());
    for c in &b.categories {
        let n = b.presets.iter().filter(|p| &p.category == c).count();
        assert!(n >= 2, "{c}: only {n}");
    }
    for p in &b.presets {
        assert!(p.purpose.ends_with('.') && p.purpose.chars().count() >= 24, "{}: purpose '{}'", p.name, p.purpose);
    }
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// How much of the first 100 ms's level is still there at 0.4..0.8 s and at 1.0..1.4 s.
fn ring(s: &Sample) -> (f32, f32) {
    let w = |a: f32, b: f32| rms(&s.mono[(a * SR) as usize..((b * SR) as usize).min(s.held)]);
    let r0 = w(0.0, 0.1).max(1e-6);
    (w(0.4, 0.8) / r0, w(1.0, 1.4) / r0)
}

/// Each category's promise, in measured terms: what a player choosing that category expects to hear.
fn category_violations(samples: &[Sample]) -> Vec<String> {
    let mut v = Vec::new();
    for s in samples {
        let f = features::analyse(&s.mono[..s.held], SR);
        let (r1, r2) = ring(s);
        let mut bad = |m: String| v.push(format!("{} [{}]: {m}", s.name, s.category));
        match s.category.as_str() {
            "Wood & Bars" | "Plucked Strings" if r2 > 0.5 => bad(format!("rings on at {:.0}% after a second", r2 * 100.0)),
            "Wood & Bars" if f.centroid < 400.0 => bad(format!("centroid {:.0} Hz is too dark for a tuned bar", f.centroid)),
            "Drums & Percussion" if r1 > 0.35 => bad(format!("still {:.0}% as loud at half a second", r1 * 100.0)),
            "Bells & Gongs" | "Glass & Crystal" if r2 < 0.15 => bad(format!("only {:.0}% left after a second: a bell rings on", r2 * 100.0)),
            "Glass & Crystal" if f.centroid < 2500.0 => bad(format!("glass with centroid {:.0} Hz", f.centroid)),
            "Bass" if f.centroid > 1700.0 => bad(format!("a bass with centroid {:.0} Hz", f.centroid)),
            "Bass" if f.low_ratio < 0.1 => bad(format!("a bass with {:.0}% of its energy below 250 Hz", f.low_ratio * 100.0)),
            "Bowed" | "Breath & Flute" | "Drones" if f.activity < 0.9 || r2 < 0.5 => bad(format!("a sustained sound that fades (active {:.0}%, {:.0}% after a second)", f.activity * 100.0, r2 * 100.0)),
            "Rattles & Particles" if f.activity < 0.8 && f.onsets < 2.0 => bad(format!("a stream that is quiet {:.0}% of the time", (1.0 - f.activity) * 100.0)),
            "Space & Textures" if r2 < 0.25 => bad(format!("only {:.0}% left after a second: not a long space", r2 * 100.0)),
            _ => {}
        }
    }
    v
}

fn limits() -> Limits {
    Limits { peak_lo: 0.25, peak_hi: 0.9, ..Limits::SYNTH }
}

#[test]
fn every_preset_sounds_in_the_level_band_releases_cleanly_and_differs_from_its_neighbours() {
    let b = bank();
    let samples: Vec<Sample> = b.presets.iter().map(|p| sample_of(&b, p)).collect();
    let all: Vec<Vec<(String, f32)>> = b.presets.iter().map(|p| full(&b, p)).collect();
    let mut v = features::violations(&samples, &all, SR, &limits(), &|_, _, _| None);
    v.extend(category_violations(&samples));
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

/// `cargo test calibrate_elements -- --ignored`: scales each preset's exciter levels so its held peak is 0.5 (or as close as the
/// controls allow, never above 1.0), and writes the bank back. Run it after changing `gen_elements.py`.
#[test]
#[ignore]
fn calibrate_elements() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/elements.json");
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let b = Bank::parse(&text).unwrap();
    for (i, p) in b.presets.iter().enumerate() {
        let mut p = p.clone();
        let mut best: Option<(f32, Vec<(String, f32)>)> = None;
        for _ in 0..5 {
            let s = sample_of(&b, &p);
            let peak = s.mono[..s.held].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let miss = (peak - 0.5).abs();
            if best.as_ref().is_none_or(|(m, _)| miss < *m) {
                best = Some((miss, p.values.clone()));
            }
            if peak < 1e-4 || miss < 0.05 {
                break;
            }
            // Exciter levels are not linear in the output; take a damped step towards the target.
            let k = (0.5 / peak).powf(0.8);
            for (l, v) in p.values.iter_mut() {
                if matches!(l.as_str(), "Strike" | "Bow" | "Blow") && *v > 0.0 {
                    *v = (*v * k).clamp(0.03, 1.0);
                }
            }
        }
        p.values = best.unwrap().1;
        let vals = doc["presets"][i]["values"].as_object_mut().unwrap();
        for (l, v) in &p.values {
            if matches!(l.as_str(), "Strike" | "Bow" | "Blow") {
                vals.insert(l.clone(), serde_json::json!((v * 1e5).round() / 1e5));
            }
        }
    }
    std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap() + "\n").unwrap();
}

/// `cargo test survey_elements -- --ignored --nocapture`: one line of measurements per preset.
#[test]
#[ignore]
fn survey_elements() {
    let b = bank();
    for p in &b.presets {
        let s = sample_of(&b, p);
        let held = features::analyse(&s.mono[..s.held], SR);
        let tail = &s.mono[s.held..];
        let end = tail.len().saturating_sub((SR * 0.15) as usize);
        let tail_peak = tail[end..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let win = |a: f32, b: f32| {
            let (i, j) = ((a * SR) as usize, ((b * SR) as usize).min(s.held));
            (s.mono[i..j].iter().map(|v| v * v).sum::<f32>() / (j - i) as f32).sqrt()
        };
        println!("SURVEYRING|{}|r0 {:.4}|r1 {:.4}|r2 {:.4}|r3 {:.4}", p.name, win(0.0, 0.1), win(0.4, 0.8), win(1.0, 1.4), win(1.6, 2.0));
        println!(
            "SURVEY|{}|{}|peak {:.3}|rms {:.4}|cen {:.0}|flat {:.2}|low {:.2}|att {:.0}|dec {:.0}|ons {:.1}|act {:.2}|tail {:.3}",
            p.name, p.category, held.peak, held.rms, held.centroid, held.flatness, held.low_ratio, held.attack_ms, held.decay_ms, held.onsets, held.activity, tail_peak
        );
    }
}

/// `cargo test survey_ominous -- --ignored --nocapture`: what the hidden Ominous model does with each exciter.
#[test]
#[ignore]
fn survey_ominous() {
    let mk = |st: f32, bo: f32, bl: f32, sp: f32| -> (String, Vec<(String, f32)>) {
        (format!("st{st} bo{bo} bl{bl} sp{sp}"), vec![("Model".into(), 1.0), ("Strike".into(), st), ("Bow".into(), bo), ("Blow".into(), bl), ("Space".into(), sp / 2.0), ("Octave".into(), 0.5)])
    };
    let b = bank();
    for (n, v) in [mk(0.8, 0.0, 0.0, 0.5), mk(0.0, 0.8, 0.0, 0.5), mk(0.0, 0.0, 0.8, 0.5), mk(0.5, 0.5, 0.5, 0.5), mk(1.0, 1.0, 1.0, 0.5), mk(0.8, 0.0, 0.0, 1.5), mk(0.0, 1.0, 0.0, 1.0)] {
        let p = GPreset { name: n, category: "x".into(), character: "x".into(), purpose: "x".into(), values: v, user: false };
        let s = sample_of(&b, &p);
        let f = features::analyse(&s.mono[..s.held], SR);
        println!("OMI|{}|peak {:.3}|rms {:.4}|cen {:.0}|act {:.2}", p.name, f.peak, f.rms, f.centroid, f.activity);
    }
}
