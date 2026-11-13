//! The Rings factory bank (`assets/presets/rings.json`): every label is a real control, and every preset is played through the
//! real audio path (a note struck, then released) and held to the acceptance harness (docs/PRESETS.md).
use super::*;
use crate::app::{App, Input, Param};
use crate::presets::bank::{Bank, GPreset};
use crate::presets::features::{self, Limits, Sample};

const SR: f32 = 48_000.0;

fn app() -> RingsApp {
    crate::test_rng::isolate();
    let modbus = ModBus::new();
    MiApp::new(Rings::new(&modbus, Arc::new(AudioBus::new()), &MixerBus::new()), Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)))
}

fn bank() -> Bank {
    Bank::for_app("rings").expect("assets/presets/rings.json parses")
}

fn params_of(v: &[(String, f32)]) -> Vec<Param> {
    v.iter().map(|(l, n)| Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect()
}

/// What the preset sheet does on a tap: the bank's init, then the preset's own values.
fn load(a: &mut RingsApp, b: &Bank, p: &GPreset) {
    a.restore_params(&params_of(&b.init));
    a.restore_params(&params_of(&p.values));
}

fn full(b: &Bank, p: &GPreset) -> Vec<(String, f32)> {
    b.init.iter().map(|(l, v)| (l.clone(), p.values.iter().find(|(k, _)| k == l).map_or(*v, |(_, x)| *x))).collect()
}

const HELD_BLOCKS: usize = 188;
const TAIL_BLOCKS: usize = 560;

fn play(a: &mut RingsApp, pad: usize) -> (Vec<f32>, usize) {
    let mut p = a.audio_processor().unwrap();
    let mut buf = vec![0.0f32; 512 * 2];
    let mut mono = Vec::new();
    for _ in 0..4 {
        p.process(&mut buf, 2, SR);
    }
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
    assert!(b.presets.len() >= 60, "{} presets", b.presets.len());
    for c in &b.categories {
        let n = b.presets.iter().filter(|p| &p.category == c).count();
        assert!(n >= 4, "{c}: only {n}");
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

/// Each category's promise, in measured terms.
fn category_violations(samples: &[Sample]) -> Vec<String> {
    let mut v = Vec::new();
    for s in samples {
        let f = features::analyse(&s.mono[..s.held], SR);
        let (r1, r2) = ring(s);
        let mut bad = |m: String| v.push(format!("{} [{}]: {m}", s.name, s.category));
        match s.category.as_str() {
            "Mallets & Bars" | "Plucked Strings" if r2 > 0.5 => bad(format!("rings on at {:.0}% after a second", r2 * 100.0)),
            "Bells & Gongs" if r2 < 0.1 => bad(format!("only {:.0}% left after a second: a bell rings on", r2 * 100.0)),
            "Reverb Strings" if r2 < 0.1 => bad(format!("only {:.0}% left after a second: not a long space", r2 * 100.0)),
            "Percussion" if r1 > 0.3 => bad(format!("still {:.0}% as loud at half a second", r1 * 100.0)),
            "Bass" if f.centroid > 1700.0 => bad(format!("a bass with centroid {:.0} Hz", f.centroid)),
            "Bass" if f.low_ratio < 0.1 => bad(format!("a bass with {:.0}% of its energy below 250 Hz", f.low_ratio * 100.0)),
            "Chord Strums" if r2 < 0.1 => bad(format!("a chord that is gone after a second ({:.0}%)", r2 * 100.0)),
            _ => {}
        }
    }
    v
}

fn limits() -> Limits {
    Limits { peak_lo: 0.08, peak_hi: 0.95, ..Limits::SYNTH }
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

/// `cargo test survey_rings -- --ignored --nocapture`: one line of measurements per preset.
#[test]
#[ignore]
fn survey_rings() {
    let b = bank();
    for p in &b.presets {
        let s = sample_of(&b, p);
        let held = features::analyse(&s.mono[..s.held], SR);
        let tail = &s.mono[s.held..];
        let end = tail.len().saturating_sub((SR * 0.15) as usize);
        let tail_peak = tail[end..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let (r1, r2) = ring(&s);
        println!(
            "SURVEY|{}|{}|peak {:.3}|rms {:.4}|cen {:.0}|flat {:.2}|low {:.2}|att {:.0}|dec {:.0}|ons {:.1}|act {:.2}|tail {:.3}|r1 {:.2}|r2 {:.2}",
            p.name, p.category, held.peak, held.rms, held.centroid, held.flatness, held.low_ratio, held.attack_ms, held.decay_ms, held.onsets, held.activity, tail_peak, r1, r2
        );
    }
}
