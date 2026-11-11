//! The Circuits factory bank through the generic preset backend. The shared acceptance harness separates presets by
//! how they sound; at M1 a preset is a *unit* (serial, age, temperature) and differs from the others by cents of
//! tuning, so this file measures what each preset must do instead: it loads through the real `Generic` backend, plays
//! through the real audio processor, sits at a sane level, dies away on release, and gives the pitch the part model
//! predicts for its unit.
use super::engine::*;
use super::params::*;
use super::*;
use crate::presets::{bank::Bank, generic::Generic, store::Store};

const SR: f32 = 48_000.0;

fn fresh() -> CircuitsApp {
    CircuitsApp::new(Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None)
}

fn measure_cents(x: &[f32]) -> f32 {
    let mut first = None;
    let (mut last, mut n) = (0.0f32, 0u32);
    for i in 1..x.len() {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            let t = (i - 1) as f32 + (-x[i - 1]) / (x[i] - x[i - 1]);
            if first.is_none() {
                first = Some(t);
            } else {
                n += 1;
                last = t;
            }
        }
    }
    1200.0 * (n as f32 * SR / (last - first.unwrap()) / 440.0).log2()
}

/// A4 held for 3 s then released for 3 s: (mono samples, index where the release starts).
fn play(a: &mut CircuitsApp) -> (Vec<f32>, usize) {
    let mut p = a.audio_processor().unwrap();
    let key = |a: &mut CircuitsApp, v: u8| {
        let mut input = Input::default();
        input.midi_keys.0[69] = v;
        a.tick(&input);
    };
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 1024];
    let mut run = |p: &mut Box<dyn AudioProcessor>, secs: f32, out: &mut Vec<f32>| {
        for _ in 0..(secs * SR / 512.0) as usize {
            p.process(&mut buf, 2, SR);
            out.extend(buf.iter().step_by(2));
        }
    };
    key(a, 100);
    run(&mut p, 3.0, &mut out);
    let held = out.len();
    key(a, 0);
    run(&mut p, 3.0, &mut out);
    (out, held)
}

/// What the reference collection's sine core is out of tune by at A4 for the unit the controls ask for: the same block
/// the graph runs (block 1, voice 0), driven for a few chunks at the pitch of A4.
fn model_cents(env: super::model::Env) -> f32 {
    use super::blocks::*;
    let rises = super::model::expconv::Rises { q1: RISE_PAIR_K, q2: RISE_PAIR_K, res: RISE_RES_K };
    let mut u = make(Kind::Sine, env.serial, 1 << 8);
    let knob = collections::build(0).nodes[1].knob;
    u.update(&Upd { env: &env, th: &rises, rail: Rail::NOMINAL, sr: SR }, &knob);
    let mut inp = [[0.0f32; CHUNK]; MAXI];
    inp[0] = [0.75; CHUNK];
    let mut out = [[0.0f32; CHUNK]; MAXO];
    let c = Ctx { sr: SR, rail: 1.0, vc: Vc::default(), quality: 2 };
    for _ in 0..4 {
        u.process(&inp, &mut out, CHUNK, &c);
    }
    u.pitch_error_cents().unwrap()
}

#[test]
fn every_circuits_preset_loads_sounds_releases_and_gives_the_pitch_its_unit_must() {
    let bank = Bank::for_app("circuits").expect("bank");
    assert!(bank.presets.len() >= 24, "{} presets", bank.presets.len());
    let labels: Vec<String> = fresh().instance_params().into_iter().map(|p| p.label).collect();
    for p in &bank.presets {
        for (l, _) in &p.values {
            assert!(labels.contains(l), "{}: '{l}' is not a control of the app", p.name);
        }
        assert!(p.name.len() <= 24 && !p.purpose.is_empty(), "{}", p.name);
        assert!(!p.values.iter().any(|(l, _)| l == "Level"), "{}: a preset never moves the loudness", p.name);
    }
    for (l, _) in &bank.init {
        assert!(labels.contains(l), "init: '{l}' is not a control of the app");
    }
    assert_eq!(bank.init.len(), labels.len(), "init must name every control, or a preset inherits the last one");
    let mut seen: Vec<(String, f32)> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    for (i, pr) in bank.presets.iter().enumerate() {
        let mut a = fresh();
        let dir = std::env::temp_dir().join(format!("circuits-bank-{}-{i}", std::process::id()));
        let store = Store::new(dir.clone());
        let mut g = Generic::new(bank.clone(), &store, &mut a);
        assert!(g.load(&mut a, i));
        let reference = a.sh.pick(P_COLL) == 0;
        let want = model_cents(a.sh.env_from_controls());
        let flat = model_cents(super::model::Env { t_amb: 25.0, ..a.sh.env_from_controls() });
        let (mono, held) = play(&mut a);
        let peak = mono[..held].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let tail_pk = mono[mono.len() - 4800..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        eprintln!("PEAK {:20} {peak:.3} tail {tail_pk:.5}", pr.name);
        if !(0.1..0.9).contains(&peak) {
            bad.push(format!("{}: peak {peak}", pr.name));
        }
        if reference {
            let got = measure_cents(&mono[held / 3..held]);
            assert!((got - want).abs() < 0.7, "{}: measured {got} cents, the unit's parts give {want}", pr.name);
        }
        let tail = mono[mono.len() - 4800..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if tail >= 1e-3 {
            bad.push(format!("{}: still sounding after the release ({tail})", pr.name));
        }
        seen.push((pr.name.clone(), want - flat));
        let _ = std::fs::remove_dir_all(dir);
    }
    assert!(bad.is_empty(), "{bad:#?}");
    let by = |n: &str| seen.iter().find(|(k, _)| k == n).unwrap().1;
    assert!(seen.iter().find(|(k, _)| k == "Reference New").unwrap().1.abs() < 0.01);
    assert!(by("Reference Warm").abs() < 8.0, "the tempco resistor keeps a cool room within a few cents of 25 C: {}", by("Reference Warm"));
}

#[test]
fn units_differ_and_no_preset_stores_anything_but_the_environment() {
    let bank = Bank::for_app("circuits").expect("bank");
    for c in ["Fresh", "Aged", "Climate"] {
        assert!(bank.presets.iter().filter(|p| p.category == c).count() >= 8, "{c}");
    }
    let mut keys: Vec<String> = bank.presets.iter().map(|p| format!("{:?}", p.values)).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), bank.presets.len(), "two presets are the same unit");
    let allowed = ["Age", "Temp", "Warm-up", "Serial", "Chaos", "Collection"];
    for p in &bank.presets {
        for (l, _) in &p.values {
            assert!(allowed.contains(&l.as_str()), "{}: {l} is not part of a unit", p.name);
        }
    }
    // a load always leaves the quality on its default (HIGH)
    assert_eq!(bank.init.iter().find(|(l, _)| l == "Quality").map(|(_, v)| *v), Some(DEFS[P_QUALITY].def));
}
