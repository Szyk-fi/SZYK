//! COLOSSUS's factory bank through the shared acceptance harness (`crate::presets::features`), and the checks that
//! the bank and the voice keys only name controls that exist.
use super::params::*;
use super::tests::rig;
use super::*;
use crate::app::Input;
use crate::presets::bank::Bank;
use crate::presets::features::{self, Features, Limits, Sample};
use crate::presets::generic::Generic;
use crate::presets::store::Store;

const SR: f32 = 48_000.0;
const HELD: f32 = 2.0;
const TAIL: f32 = 6.0;

fn bank() -> Bank {
    Bank::parse(include_str!("../../../assets/presets/colossus.json")).expect("the bank parses")
}

/// The chord (as pad ranks) a category is judged on.
fn ranks(category: &str) -> &'static [usize] {
    match category {
        "Bass" => &[0],
        "Leads" => &[7],
        "Effects" => &[5],
        "Soundscapes" => &[0, 7],
        _ => &[0, 4, 7],
    }
}

fn input(category: &str, down: bool) -> Input {
    let mut i = Input::default();
    if down {
        for &k in ranks(category) {
            let pad = crate::app::play_kit::rank_pad(k);
            i.grid[pad] = true;
            i.pad_pressure[pad] = crate::app::SIM_PAD_PRESSURE;
        }
    }
    i
}

/// The preset loaded the way the sheet loads it, played on the pads, released, and rendered on.
fn play(bank: &Bank, idx: usize) -> (Sample, Vec<(String, f32)>) {
    let mut r = rig();
    let dir = std::env::temp_dir().join(format!("portamax-colossus-{}", std::process::id()));
    let store = Store::new(dir);
    let mut g = Generic::new(bank.clone(), &store, &mut r.a);
    assert!(g.load(&mut r.a, idx), "preset {idx} loads");
    let params: Vec<(String, f32)> = r.a.instance_params().into_iter().filter(|p| p.label != crate::clock::TRANSPORT_LABEL).filter_map(|p| p.norm.map(|n| (p.label, n))).collect();
    let cat = bank.presets[idx].category.clone();
    r.a.tick(&input(&cat, true));
    let (l, rr) = r.render((HELD * SR / 512.0) as usize);
    let held = l.len();
    let mut mono: Vec<f32> = l.iter().zip(&rr).map(|(a, b)| 0.5 * (a + b)).collect();
    r.a.tick(&input(&cat, false));
    let (l, rr) = r.render((TAIL * SR / 512.0) as usize);
    mono.extend(l.iter().zip(&rr).map(|(a, b)| 0.5 * (a + b)));
    (Sample { name: bank.presets[idx].name.clone(), category: cat, mono, held }, params)
}

fn rules(category: &str, f: &Features, _tail: &Features) -> Option<String> {
    let fail = |m: String| Some(m);
    match category {
        "Bass" if f.centroid > 2400.0 => fail(format!("a bass with centroid {:.0} Hz", f.centroid)),
        "Leads" if f.centroid < 250.0 => fail(format!("a lead with centroid {:.0} Hz", f.centroid)),
        "Pads" if f.attack_ms < 100.0 => fail(format!("a pad that attacks in {:.0} ms", f.attack_ms)),
        "Soundscapes" if f.attack_ms < 200.0 => fail(format!("a soundscape that attacks in {:.0} ms", f.attack_ms)),
        "Keys" if f.decay_ms > 3500.0 => fail(format!("a key sound that rings for {:.0} ms", f.decay_ms)),
        _ => None,
    }
}

#[test]
fn the_bank_has_over_a_hundred_presets_in_the_twelve_categories() {
    let b = bank();
    assert!(b.presets.len() >= 130, "{} presets", b.presets.len());
    for c in ["Brass", "Strings", "Pads", "Leads", "Bass", "Keys", "Organ", "Effects", "Soundscapes", "Noir", "Neon", "Menace"] {
        let n = b.presets.iter().filter(|p| p.category == c).count();
        assert!(n >= 8, "{c}: only {n}");
    }
    assert_eq!(b.categories.len(), 12);
    for p in &b.presets {
        assert!(p.purpose.ends_with('.') && p.purpose.chars().count() >= 40, "{}: purpose '{}'", p.name, p.purpose);
        assert!(!p.character.is_empty());
    }
}

#[test]
fn the_bank_and_the_voice_keys_only_name_controls_that_exist_and_no_trade_names() {
    let labels: Vec<&str> = defs().iter().map(|d| d.label.as_str()).collect();
    let b = bank();
    for (l, _) in &b.init {
        assert!(labels.contains(&l.as_str()), "init names '{l}'");
    }
    assert_eq!(b.init.len(), N_PARAMS, "the init is every control");
    for p in &b.presets {
        for (l, _) in &p.values {
            assert!(labels.contains(&l.as_str()), "{}: '{l}' is not a control", p.name);
        }
    }
    let raw: serde_json::Value = serde_json::from_str(include_str!("../../../assets/colossus/voices.json")).unwrap();
    for (v, vd) in voices().iter().enumerate() {
        for (k, (_, vals)) in vd.variants.iter().enumerate() {
            let named = raw["voices"][v]["variants"][k]["values"].as_object().unwrap().len();
            assert_eq!(vals.len(), named, "{}: every name in the voice resolves to a control", vd.name);
        }
    }
    let text = [include_str!("../../../assets/presets/colossus.json"), include_str!("../../../assets/colossus/voices.json"), include_str!("../../../apps/colossus/manifest.toml")].join("\n").to_lowercase();
    for bad in ["yamaha", "cs-80", "cs80", "cs 80", "vangelis", "blade runner", "moog", "wurlitzer", "hohner"] {
        assert!(!text.contains(bad), "'{bad}' appears in the bank, the voices or the manifest");
    }
}

#[test]
fn every_preset_sounds_in_the_level_band_releases_cleanly_and_differs_from_its_neighbours() {
    let b = bank();
    let mut samples = Vec::new();
    let mut params = Vec::new();
    for i in 0..b.presets.len() {
        let (s, p) = play(&b, i);
        samples.push(s);
        params.push(p);
    }
    if let Ok(p) = std::env::var("PRESET_REPORT") {
        std::fs::write(p, features::report(&samples, SR)).unwrap();
    }
    let v = features::violations(&samples, &params, SR, &Limits::SYNTH, &rules);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

#[test]
fn loading_a_preset_never_inherits_the_one_before() {
    let b = bank();
    let mut r = rig();
    let dir = std::env::temp_dir().join(format!("portamax-colossus-inherit-{}", std::process::id()));
    let store = Store::new(dir);
    let mut g = Generic::new(b.clone(), &store, &mut r.a);
    let snap = |a: &ColossusApp| (0..N_PARAMS).map(|i| a.sh.n(i)).collect::<Vec<f32>>();
    g.load(&mut r.a, 5);
    let direct = snap(&r.a);
    g.load(&mut r.a, 40);
    g.load(&mut r.a, 5);
    assert_eq!(direct, snap(&r.a));
}

/// `cargo test --release --bin portamax-sim calibrate_colossus -- --ignored`: sets each preset's Master so that its held
/// chord peaks near 0.5, and writes the bank back. Run it after changing `tools/gen_colossus.py`.
#[test]
#[ignore]
fn calibrate_colossus() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/colossus.json");
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let b = Bank::parse(&text).unwrap();
    let master = defs().iter().position(|d| d.label == "Master").unwrap();
    for (i, p) in b.presets.iter().enumerate() {
        let mut m = p.values.iter().find(|(l, _)| l == "Master").map(|(_, v)| *v).unwrap_or(0.6);
        let mut pk = 0.0;
        for _ in 0..5 {
            let mut bank = b.clone();
            for (l, v) in bank.presets[i].values.iter_mut() {
                if l == "Master" {
                    *v = m;
                }
            }
            let (s, _) = play(&bank, i);
            pk = s.mono[..s.held].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            if pk < 1e-5 {
                break;
            }
            let next = (m * 0.5 / pk).clamp(0.05, 1.0);
            if (next - m).abs() < 0.004 {
                break;
            }
            m = next;
        }
        eprintln!("{:<24} master {m:.3} peak {pk:.3}", p.name);
        doc["presets"][i]["values"]["Master"] = serde_json::json!((m * 1000.0).round() / 1000.0);
    }
    let _ = master;
    std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
}
