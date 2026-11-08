//! The Atlas sheet bank (`assets/atlas/bank.json`) through the shared acceptance harness (docs/PRESETS.md), and the sheet's source.
use super::*;
use crate::app::PresetSource;
use crate::presets::features::{self, Limits, Sample};

const SR: f32 = 48_000.0;
const HELD_S: f32 = 1.5;
const TAIL_S: f32 = 3.0;

fn app() -> AtlasApp {
    AtlasApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}

fn pads(on: &[usize]) -> Input {
    Input { grid: std::array::from_fn(|k| on.contains(&k)), ..Default::default() }
}

fn block(p: &mut Box<dyn AudioProcessor>, mono: &mut Vec<f32>) {
    let mut buf = vec![0.0f32; 512 * 2];
    p.process(&mut buf, 2, SR);
    mono.extend(buf.chunks(2).map(|f| (f[0] + f[1]) * 0.5));
}

/// The bank patch `i` played the way the sheet plays it: loaded, two pads held, then released.
fn sample_of(i: usize) -> Sample {
    sample_at(i, None)
}

fn sample_at(i: usize, level_db: Option<f32>) -> Sample {
    let mut a = app();
    let idx = a.library.iter().position(|e| matches!(e.source, Source::Bank(k) if k == i)).unwrap();
    assert!(PresetSource::load(&mut a, idx), "{}: {}", a.library[idx].name, a.status);
    if let Some(db) = level_db {
        a.s.set_b(B::Level, db);
    }
    let mut p = a.audio_processor().unwrap();
    let mut mono = Vec::new();
    for _ in 0..4 {
        block(&mut p, &mut mono);
    }
    mono.clear();
    a.tick(&pads(&[12, 14]));
    for _ in 0..(HELD_S * SR / 512.0) as usize {
        block(&mut p, &mut mono);
    }
    let held = mono.len();
    a.tick(&Input::default());
    for _ in 0..(TAIL_S * SR / 512.0) as usize {
        block(&mut p, &mut mono);
    }
    Sample { name: a.library[idx].name.clone(), category: a.library[idx].category.clone(), mono, held }
}

fn patches() -> Vec<Patch> {
    bank().iter().map(|j| Patch::from_json(j).unwrap()).collect()
}

fn params_of(p: &Patch) -> Vec<(String, f32)> {
    p.params.iter().map(|s| (s.name.clone(), ParamMap::from_spec(s).norm(s.default))).collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// How much of the first 100 ms's level is left at 0.4..0.8 s of the held part.
fn ring(s: &Sample) -> f32 {
    let w = |a: f32, b: f32| rms(&s.mono[(a * SR) as usize..((b * SR) as usize).min(s.held)]);
    w(0.4, 0.8) / w(0.0, 0.1).max(1e-6)
}

fn category_violations(samples: &[Sample]) -> Vec<String> {
    let mut v = Vec::new();
    for s in samples {
        let f = features::analyse(&s.mono[..s.held], SR);
        let r = ring(s);
        let mut bad = |m: String| v.push(format!("{} [{}]: {m}", s.name, s.category));
        match s.category.as_str() {
            "Drums" if r > 0.3 => bad(format!("still {:.0}% as loud at half a second", r * 100.0)),
            "Bass" if f.centroid > 2500.0 => bad(format!("a bass with centroid {:.0} Hz", f.centroid)),
            "Bass" if f.low_ratio < 0.1 => bad(format!("a bass with {:.0}% of its energy below 250 Hz", f.low_ratio * 100.0)),
            "Pads" | "Drones" if r < 0.3 => bad(format!("only {:.0}% left at half a second: not a sustained sound", r * 100.0)),
            _ => {}
        }
    }
    v
}

#[test]
fn the_bank_is_real_and_every_patch_is_valid() {
    let mut errs = Vec::new();
    for p in patches() {
        if let Err(e) = compile(&p, SR) {
            errs.push(format!("{}: {e:?}", p.name));
        }
    }
    assert!(errs.is_empty(), "{}", errs.join("\n"));
    let ps = patches();
    assert!(ps.len() >= 60, "{} patches", ps.len());
    let mut cats: Vec<String> = Vec::new();
    for mut p in ps {
        assert_eq!(p.version, CURRENT_VERSION, "{}", p.name);
        assert!(p.description.ends_with('.') && p.description.chars().count() >= 24, "{}: description", p.name);
        assert!(!p.tags.is_empty() && !p.category.is_empty(), "{}", p.name);
        assert!(canonical_macros(&mut p).is_empty(), "{}: macro without a slot", p.name);
        for st in &p.states {
            for id in st.params.keys() {
                assert!(p.params.iter().any(|q| &q.id == id), "{}: state sets unknown param {id}", p.name);
            }
        }
        for key in p.settings.keys() {
            assert!(SETTINGS.iter().any(|(k, _)| k == key), "{}: unknown setting {key}", p.name);
        }
        compile(&p, SR).unwrap_or_else(|e| panic!("{}: {e:?}", p.name));
        if !cats.contains(&p.category) {
            cats.push(p.category.clone());
        }
    }
    for c in &cats {
        let n = patches().iter().filter(|p| &p.category == c).count();
        assert!(n >= 4, "{c}: only {n}");
    }
}

#[test]
fn every_preset_sounds_in_the_level_band_releases_cleanly_and_differs_from_its_neighbours() {
    let ps = patches();
    let samples: Vec<Sample> = (0..ps.len()).map(sample_of).collect();
    let all: Vec<Vec<(String, f32)>> = ps.iter().map(params_of).collect();
    let mut v = features::violations(&samples, &all, SR, &Limits::SYNTH, &|_, _, _| None);
    v.extend(category_violations(&samples));
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

#[test]
fn bank_patches_stay_bounded_with_every_macro_and_morph_at_both_extremes() {
    let mut a = app();
    for i in 0..bank().len() {
        let idx = a.library.iter().position(|e| matches!(e.source, Source::Bank(k) if k == i)).unwrap();
        a.load(idx);
        let mut p = a.audio_processor().unwrap();
        a.tick(&pads(&[12, 14]));
        for extreme in [0.0, 1.0] {
            for k in 0..N_MACROS {
                a.s.macros[k].set(extreme);
            }
            a.s.morph.set(extreme);
            let mut m = Vec::new();
            for _ in 0..40 {
                block(&mut p, &mut m);
            }
            assert!(m.iter().all(|v| v.is_finite()), "{} at {extreme}: non-finite", a.library[idx].name);
            let peak = m.iter().fold(0.0f32, |x, v| x.max(v.abs()));
            assert!(peak < 4.0, "{} at {extreme}: peak {peak}", a.library[idx].name);
        }
        a.tick(&Input::default());
    }
}

#[test]
fn the_sheet_lists_loads_inits_and_randomises_without_touching_loudness() {
    let mut a = app();
    let e = a.entries();
    assert_eq!(e.len(), a.library.len());
    let cats = a.categories();
    assert!(e.iter().all(|x| cats.contains(&x.category)));
    assert!(e.iter().filter(|x| !x.user).all(|x| !x.purpose.is_empty() && !x.character.is_empty()), "every factory entry says what it is for");
    let idx = e.iter().position(|x| x.name == "Acid Bass").unwrap();
    assert!(PresetSource::load(&mut a, idx));
    assert_eq!(a.current(), Some(idx));
    assert!(!PresetSource::load(&mut a, 100_000));
    let lvl = a.patch.params.iter().position(|p| p.id == "level").unwrap();
    let before = a.s.states[0][lvl].get();
    PresetSource::mutate(&mut a, 5);
    PresetSource::randomize(&mut a, 77);
    assert_eq!(a.s.states[0][lvl].get(), before, "RANDOM keeps Level");
    assert_eq!(a.current(), None, "an edit means it is no longer the preset on the panel");
    PresetSource::init(&mut a);
    assert_eq!(a.library[a.preset].name, "Init");
}

/// Trims each patch's `level` setting so a two-note chord peaks near 0.5:
/// `cargo test --release --bin portamax-sim atlas::preset_tests::calibrate_atlas -- --ignored`
#[test]
#[ignore]
fn calibrate_atlas() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/atlas/bank.json");
    let mut doc: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for i in 0..doc.len() {
        let mut db = doc[i]["settings"]["level"].as_f64().unwrap_or(-3.0) as f32;
        for _ in 0..4 {
            let s = sample_at(i, Some(db));
            let peak = s.mono[..s.held].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            if peak < 1e-5 || (peak - 0.5).abs() < 0.05 {
                break;
            }
            db = (db + 20.0 * (0.5 / peak).log10()).clamp(-40.0, 6.0);
        }
        doc[i]["settings"]["level"] = serde_json::json!((db * 2.0).round() / 2.0);
    }
    std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
}
