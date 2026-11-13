//! Wave 1A (Dexed, Braids, Plaits): the factory banks through the shared acceptance harness.
use crate::app::{App, Input, Param};

fn ctx() -> crate::app::AppContext {
    crate::registry::manifest_contract_tests::test_context(std::sync::Arc::new(crate::modbus::ModBus::new()))
}
fn braids() -> Box<dyn App> {
    crate::apps::braids::create(&ctx(), "braids")
}
fn plaits() -> Box<dyn App> {
    crate::apps::plaits::create(&ctx(), "plaits")
}
fn dexed() -> Box<dyn App> {
    crate::apps::dexed::create(&ctx(), "dexed")
}
fn dump(a: &dyn App) {
    for p in a.instance_params() {
        println!("  {:<28} {:<22} {:?}", p.label, p.value, p.norm);
    }
}
#[test]
#[ignore]
fn dump_wave1a_controls() {
    let _ = Input::default();
    let _: Option<Param> = None;
    for (n, a) in [("braids", braids()), ("plaits", plaits()), ("dexed", dexed())] {
        println!("== {n}");
        dump(a.as_ref());
    }
}

// ---- the shared rig: a bank preset loaded the way the sheet loads it, played through the app's audio processor ----
use super::bank::Bank;
use super::features::{self, Features, Limits, Sample};
use super::generic::Generic;
use super::store::Store;
use crate::audio::AudioProcessor;

const SR: f32 = 48_000.0;

fn held_pads(pads: &[usize]) -> Input {
    let mut i = Input { grid: std::array::from_fn(|k| pads.contains(&k)), ..Input::default() };
    for &p in pads {
        i.pad_pressure[p] = crate::app::SIM_PAD_PRESSURE;
    }
    i
}
fn render(p: &mut dyn AudioProcessor, seconds: f32) -> Vec<f32> {
    let n = (seconds * SR) as usize * 2;
    let mut out = Vec::with_capacity(n);
    let mut b = [0.0f32; 512];
    while out.len() < n {
        p.process(&mut b, 2, SR);
        out.extend_from_slice(&b);
    }
    out.truncate(n);
    out
}
fn bank_of(id: &str) -> Bank {
    Bank::parse(&std::fs::read_to_string(super::export::bank_path(id)).unwrap()).unwrap_or_else(|e| panic!("{id}: {e}"))
}
/// The preset loaded into a fresh app, held on `pads` for `held` seconds, released, rendered for `tail` more seconds.
fn play(make: fn() -> Box<dyn App>, bank: &Bank, idx: usize, pads: &[usize], held: f32, tail: f32) -> (Sample, Vec<(String, f32)>) {
    crate::test_rng::isolate();
    let mut app = make();
    let dir = std::env::temp_dir().join(format!("portamax-w1a-{}-{}", bank.app, std::process::id()));
    let store = Store::new(dir.clone());
    let mut g = Generic::new(bank.clone(), &store, app.as_mut());
    assert!(g.load(app.as_mut(), idx), "{}: preset {idx} loads", bank.app);
    let params: Vec<(String, f32)> = app.instance_params().into_iter().filter(|p| p.label != crate::clock::TRANSPORT_LABEL).filter_map(|p| p.norm.map(|n| (p.label, n))).collect();
    let mut proc = app.audio_processor().expect("audio");
    app.tick(&held_pads(pads));
    let mut all = render(proc.as_mut(), held);
    let h = all.len() / 2;
    app.tick(&held_pads(&[]));
    all.extend(render(proc.as_mut(), tail));
    let mono: Vec<f32> = all.chunks(2).map(|c| 0.5 * (c[0] + c[1])).collect();
    let p = &bank.presets[idx];
    let _ = std::fs::remove_dir_all(dir);
    (Sample { name: p.name.clone(), category: p.category.clone(), mono, held: h }, params)
}
fn run_bank(make: fn() -> Box<dyn App>, id: &str, pads: &dyn Fn(&str) -> Vec<usize>, held: f32, tail: f32) -> (Bank, Vec<Sample>, Vec<Vec<(String, f32)>>) {
    let bank = bank_of(id);
    let (mut s, mut p) = (Vec::new(), Vec::new());
    for i in 0..bank.presets.len() {
        let (a, b) = play(make, &bank, i, &pads(&bank.presets[i].category), held, tail);
        s.push(a);
        p.push(b);
    }
    (bank, s, p)
}
/// `PORTAMAX_PRESET_TABLE=1` prints every preset's measured features (used when writing or tuning a bank).
fn table(samples: &[Sample]) {
    if std::env::var("PORTAMAX_PRESET_TABLE").is_err() {
        return;
    }
    for s in samples {
        let f: Features = features::analyse(&s.mono[..s.held], SR);
        let t: Features = features::analyse(&s.mono[s.held..], SR);
        let tail_peak = s.mono[s.mono.len().saturating_sub((SR * 0.15) as usize)..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        println!("{:<26} {:<20} pk {:.2} cen {:>5.0} flat {:.2} low {:.2} atk {:>5.0} dec {:>5.0} ons {:.1} act {:.2} tail {:.3} t_act {:.2}", s.name, s.category, f.peak, f.centroid, f.flatness, f.low_ratio, f.attack_ms, f.decay_ms, f.onsets, f.activity, tail_peak, t.activity);
    }
}

/// A choice control (a model, an engine) as its own label, so that two different choices count as far apart.
fn categorical(mut v: Vec<(String, f32)>, label: &str, choices: usize) -> Vec<(String, f32)> {
    if let Some(i) = v.iter().position(|(l, _)| l == label) {
        let idx = (v[i].1 * (choices - 1) as f32).round() as usize;
        v[i] = (format!("{label}={idx}"), 1.0);
    }
    v
}

fn braids_rules(category: &str, f: &Features, _t: &Features) -> Option<String> {
    match category {
        "Bass" if f.low_ratio < 0.35 => Some(format!("a bass with only {:.0}% of its energy below 250 Hz", f.low_ratio * 100.0)),
        "Pad & Swell" if f.attack_ms < 250.0 => Some(format!("a swell that arrives in {:.0} ms", f.attack_ms)),
        "Drums & Percussion" if f.decay_ms > 2500.0 => Some(format!("a drum that rings for {:.0} ms", f.decay_ms)),
        "Pluck & Keys" if f.decay_ms > 3500.0 => Some(format!("a pluck that rings for {:.0} ms", f.decay_ms)),
        _ => None,
    }
}

#[test]
fn braids_bank_is_over_a_hundred_purposeful_presets() {
    let b = bank_of("braids");
    assert!(b.presets.len() >= 100, "{} presets", b.presets.len());
    for c in &b.categories {
        assert!(b.presets.iter().filter(|p| &p.category == c).count() >= 8, "{c}");
    }
    for p in &b.presets {
        assert!(p.purpose.ends_with('.') && p.purpose.chars().count() >= 24, "{}", p.name);
    }
}

#[test]
fn braids_every_preset_sounds_releases_and_differs() {
    let (_b, s, p) = run_bank(braids, "braids", &|_| vec![12], 1.5, 5.0);
    table(&s);
    // The model is a category, not a quantity: neighbouring models are as different as distant ones.
    let p: Vec<_> = p.into_iter().map(|v| categorical(v, "Shape", 47)).collect();
    // Braids has no level control: its models are full scale by design and the mixer sets loudness, so the band's top is 1.05.
    let v = features::violations(&s, &p, SR, &Limits { peak_lo: 0.1, peak_hi: 1.05, ..Limits::SYNTH }, &braids_rules);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

fn plaits_rules(category: &str, f: &Features, t: &Features) -> Option<String> {
    match category {
        "Bass" if f.low_ratio < 0.3 => Some(format!("a bass with only {:.0}% of its energy below 250 Hz", f.low_ratio * 100.0)),
        "Drums" if f.decay_ms > 2000.0 => Some(format!("a drum that rings for {:.0} ms", f.decay_ms)),
        "Keys & Plucks" if f.activity > 0.8 => Some(format!("a pluck that sounds {:.0}% of the time", f.activity * 100.0)),
        "Bells & Mallets" if f.activity > 0.9 => Some(format!("a struck sound that never dies ({:.0}% active)", f.activity * 100.0)),
        "Pad & Strings" if f.attack_ms < 100.0 => Some(format!("a pad that arrives in {:.0} ms", f.attack_ms)),
        "Arp & Rhythm" if f.onsets < 2.0 => Some(format!("an arp with {:.1} onsets a second", f.onsets)),
        _ => {
            let _ = t;
            None
        }
    }
}

#[test]
fn plaits_bank_is_purposeful_and_every_label_exists() {
    let b = bank_of("plaits");
    assert!(b.presets.len() >= 100, "{} presets", b.presets.len());
    assert_eq!(b.first, ["Firmware", "Engine"]);
    // Every named control is one the engine actually shows once the engine is set (a typo would be ignored silently).
    for i in 0..b.presets.len() {
        let mut app = plaits();
        let dir = std::env::temp_dir().join(format!("portamax-w1a-labels-{}", std::process::id()));
        let store = Store::new(dir.clone());
        let mut g = Generic::new(b.clone(), &store, app.as_mut());
        assert!(g.load(app.as_mut(), i));
        let labels: Vec<String> = app.instance_params().into_iter().map(|p| p.label).collect();
        for (l, v) in &b.presets[i].values {
            assert!(labels.contains(l), "{}: no control '{l}' after loading (has {labels:?})", b.presets[i].name);
            let got = app.instance_params().into_iter().find(|p| &p.label == l).and_then(|p| p.norm).unwrap();
            assert!((got - v).abs() < 0.07, "{}: {l} asked {v}, got {got}", b.presets[i].name);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn plaits_every_preset_sounds_releases_and_differs() {
    let arp = |c: &str| if c == "Arp & Rhythm" { vec![12, 13, 14] } else { vec![12] };
    let (_b, s, p) = run_bank(plaits, "plaits", &arp, 2.0, 5.0);
    table(&s);
    let p: Vec<_> = p.into_iter().map(|v| categorical(v, "Engine", 24)).collect();
    let v = features::violations(&s, &p, SR, &Limits { peak_lo: 0.1, peak_hi: 1.05, ..Limits::SYNTH }, &plaits_rules);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

/// `cargo test explore_plaits_fm -- --ignored --nocapture` with PORTAMAX_PRESET_TABLE=1: the three 6-operator banks, 32 patch positions each.
#[test]
#[ignore]
fn explore_plaits_fm() {
    let mut presets = Vec::new();
    for (e, eng) in [("6-OP FM A", 2usize), ("6-OP FM B", 3), ("6-OP FM C", 4)] {
        for k in 0..32 {
            presets.push(serde_json::json!({"name": format!("{e} {k:02}"), "category": "FM Patches", "character": "x", "purpose": "exploration only, not shipped",
                "values": {"Firmware": 0.0, "Engine": eng as f32 / 23.0, "Patch": k as f32 / 31.0, "Index": 0.5, "Mod": 0.5, "Decay": 0.5, "Sustain": 0.0, "Release": 0.3}}));
        }
    }
    let doc = serde_json::json!({"app": "plaits", "categories": ["FM Patches"], "first": ["Firmware", "Engine"], "presets": presets});
    let bank = Bank::parse(&doc.to_string()).unwrap();
    let mut samples = Vec::new();
    for i in 0..bank.presets.len() {
        samples.push(play(plaits, &bank, i, &[12], 1.5, 3.0).0);
    }
    std::env::set_var("PORTAMAX_PRESET_TABLE", "1");
    table(&samples);
}

// ---- Dexed: the native preset sheet (96 factory voices over three DX7 banks, the rest under "Imported") ----
fn dexed_sheet() -> Vec<crate::app::PresetEntry> {
    let mut a = dexed();
    a.presets().expect("dexed has a sheet").entries()
}
fn dexed_play(idx: usize, held: f32, tail: f32) -> (Sample, Vec<(String, f32)>) {
    crate::test_rng::isolate();
    let mut app = dexed();
    let e = app.presets().unwrap().entries()[idx].clone();
    assert!(app.presets().unwrap().load(idx), "{}: loads", e.name);
    assert_eq!(app.presets().unwrap().current(), Some(idx), "{}: current after load", e.name);
    let mut proc = app.audio_processor().expect("audio");
    app.tick(&held_pads(&[12]));
    let mut all = render(proc.as_mut(), held);
    let h = all.len() / 2;
    app.tick(&held_pads(&[]));
    all.extend(render(proc.as_mut(), tail));
    let mono: Vec<f32> = all.chunks(2).map(|c| 0.5 * (c[0] + c[1])).collect();
    // A voice is a choice, not a quantity: each one is its own label, so any two differ fully.
    let params = vec![(format!("Voice={}", e.name), 1.0)];
    (Sample { name: e.name, category: e.category, mono, held: h }, params)
}
fn dexed_rules(category: &str, f: &Features, _t: &Features) -> Option<String> {
    match category {
        "Bass" if f.low_ratio < 0.3 => Some(format!("a bass with only {:.0}% of its energy below 250 Hz", f.low_ratio * 100.0)),
        "Percussion" if f.decay_ms > 2500.0 => Some(format!("a percussion voice that rings for {:.0} ms", f.decay_ms)),
        "Strings & Pads" if f.attack_ms < 4.0 => Some(format!("a string or pad with no attack ({:.0} ms)", f.attack_ms)),
        _ => None,
    }
}

#[test]
fn dexed_sheet_lists_96_factory_voices_by_category_and_the_rest_as_imported() {
    let e = dexed_sheet();
    let factory: Vec<_> = e.iter().filter(|x| x.category != "Imported").collect();
    assert_eq!(factory.len(), 96, "factory voices");
    let mut cats = std::collections::BTreeMap::new();
    for x in &factory {
        *cats.entry(x.category.clone()).or_insert(0) += 1;
        assert!(x.purpose.ends_with('.') && x.purpose.chars().count() >= 24, "{}", x.name);
    }
    println!("{cats:?}");
    for (c, n) in &cats {
        assert!(*n >= 6, "{c}: {n}");
    }
    assert!(e.iter().any(|x| x.category == "Imported"), "Giorgio Robino's bank shows up");
    let mut a = dexed();
    let p = a.presets().unwrap();
    assert!(!p.load(100_000));
    assert!(p.save_user("x", "Keys").is_err());
    p.randomize(7);
    p.mutate(3);
    p.init();
    assert_eq!(p.current(), Some(0));
}

#[test]
fn dexed_every_factory_voice_sounds_releases_and_differs() {
    let n = dexed_sheet().iter().filter(|x| x.category != "Imported").count();
    let (mut s, mut p) = (Vec::new(), Vec::new());
    for i in 0..n {
        let (a, b) = dexed_play(i, 1.5, 4.0);
        s.push(a);
        p.push(b);
    }
    table(&s);
    // FM voices on one held note differ in ways the seven-feature vector only partly sees (a marimba and a kalimba measure 0.014
    // apart), so the audio floor is 0.01; that each voice really is its own is checked on the operator data in make_dx7_extra.py.
    let lim = Limits { peak_lo: 0.02, peak_hi: 1.0, min_audio: 0.01, ..Limits::SYNTH };
    let v = features::violations(&s, &p, SR, &lim, &dexed_rules);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

// ---- June-60: the style banks (100 presets derived from the 12 originals) ----
fn june60() -> Box<dyn App> {
    crate::apps::june60::create(&ctx(), "june60")
}
fn june_keys(notes: &[u8]) -> Input {
    let mut k = [0u8; 128];
    for n in notes {
        k[*n as usize] = 100;
    }
    Input { midi_keys: crate::app::MidiKeys(k), ..Input::default() }
}
/// The preset loaded the way the sheet loads it, a held chord for 2 s, then released and rendered for 4 s more.
fn june_play(bank: &Bank, idx: usize) -> (Sample, Vec<(String, f32)>) {
    crate::test_rng::isolate();
    let mut app = june60();
    let dir = std::env::temp_dir().join(format!("portamax-june-{}-{}", idx, std::process::id()));
    let store = Store::new(dir.clone());
    let mut g = Generic::new(bank.clone(), &store, app.as_mut());
    assert!(g.load(app.as_mut(), idx), "june_60: preset {idx} loads");
    let params: Vec<(String, f32)> = app.instance_params().into_iter().filter(|p| p.label != crate::clock::TRANSPORT_LABEL && p.label != "Patch").filter_map(|p| p.norm.map(|n| (p.label, n))).collect();
    let mut proc = app.audio_processor().expect("audio");
    app.tick(&june_keys(&[48, 55]));
    let mut all = render(proc.as_mut(), 2.0);
    let h = all.len() / 2;
    app.tick(&june_keys(&[]));
    all.extend(render(proc.as_mut(), 4.0));
    let mono: Vec<f32> = all.chunks(2).map(|c| 0.5 * (c[0] + c[1])).collect();
    let p = &bank.presets[idx];
    let _ = std::fs::remove_dir_all(dir);
    (Sample { name: p.name.clone(), category: p.category.clone(), mono, held: h }, params)
}

fn june_rules(_category: &str, _f: &Features, _t: &Features) -> Option<String> {
    None
}

#[test]
fn june60_bank_is_over_a_hundred_purposeful_presets_and_keeps_the_originals() {
    let b = bank_of("june_60");
    assert!(b.presets.len() >= 112, "{} presets", b.presets.len());
    let originals = ["Init Saw", "Brass", "Strings", "Warm Pad", "Sub Bass", "Pluck", "Fat Lead", "Wobble", "Organ", "Sweep", "Wind", "E-Piano"];
    for (i, n) in originals.iter().enumerate() {
        assert_eq!(&b.presets[i].name, n);
    }
    for c in b.categories.iter().skip(8) {
        assert!(b.presets.iter().filter(|p| &p.category == c).count() >= 15, "{c}");
    }
    for p in &b.presets {
        assert!(p.purpose.ends_with('.') && p.purpose.chars().count() >= 24, "{}", p.name);
    }
}

#[test]
fn june60_every_preset_sounds_releases_and_differs() {
    let b = bank_of("june_60");
    let (mut s, mut p) = (Vec::new(), Vec::new());
    for i in 0..b.presets.len() {
        let (a, v) = june_play(&b, i);
        s.push(a);
        p.push(v);
    }
    table(&s);
    let v = features::violations(&s, &p, SR, &Limits { peak_lo: 0.1, peak_hi: 1.05, ..Limits::SYNTH }, &june_rules);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

/// `cargo test calibrate_june60 -- --ignored`: sets each new preset's Level so that its held peak is 0.5 (the 12 originals are left as they are), and writes the bank back.
/// Run it after changing `tools/gen_june60.py`; the acceptance test checks the result.
#[test]
#[ignore]
fn calibrate_june60() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/june_60.json");
    let mut doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let n = doc["presets"].as_array().unwrap().len();
    for i in 12..n {
        let mut level = doc["presets"][i]["values"].get("Level").and_then(|v| v.as_f64()).unwrap_or(0.8);
        let mut peak = 0.0f32;
        for _ in 0..6 {
            doc["presets"][i]["values"]["Level"] = serde_json::json!(level);
            let b = Bank::parse(&doc.to_string()).unwrap();
            let (s, _) = june_play(&b, i);
            peak = s.mono[..s.held].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            if peak < 1e-6 {
                break;
            }
            let next = (level * (0.5 / peak as f64)).clamp(0.05, 1.0);
            if (next - level).abs() < 0.01 {
                break;
            }
            level = next;
        }
        eprintln!("{:<24} level {level:.3} peak {peak:.3}", doc["presets"][i]["name"].as_str().unwrap());
        doc["presets"][i]["values"]["Level"] = serde_json::json!((level * 1000.0).round() / 1000.0);
    }
    std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
}
