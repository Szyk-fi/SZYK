//! The Prophet's factory bank through the shared acceptance harness (`crate::presets::features`) and the sheet's source.
use super::*;
use super::sheet::{SAVED, STARTING};
use crate::app::{MidiKeys, PresetSource};
use crate::presets::features::{self, Features, Limits, Sample};

const SR: f32 = 48000.0;
const HELD: f32 = 1.5;
const TAIL: f32 = 4.0;

fn app_in(tag: &str) -> ProphetApp {
    let dir = std::env::temp_dir().join(format!("rev2-presets-{tag}-{}", std::process::id()));
    ProphetApp::with_dirs(
        Arc::new(ModBus::new()),
        Arc::new(AudioBus::new()),
        Arc::new(MixerBus::new()),
        Path::new("/tmp/no-rev2-import"),
        &dir.join("saves"),
    )
}
fn cleanup(tag: &str) {
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("rev2-presets-{tag}-{}", std::process::id())));
}
fn keys(notes: &[u8]) -> Input {
    let mut k = [0u8; 128];
    for n in notes {
        k[*n as usize] = 100;
    }
    Input { midi_keys: MidiKeys(k), ..Input::default() }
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
/// The preset played the way its `play` notes say: held, then released, mixed to mono.
fn sample_of(p: &bank::Preset, volume: Option<u8>) -> Sample {
    let mut a = app_in("sample");
    let mut patch = p.patch();
    if let Some(v) = volume {
        patch.data[28] = v;
    }
    a.apply_patch(patch);
    let mut proc = a.audio_processor().unwrap();
    a.tick(&keys(&p.play));
    let mut all = render(proc.as_mut(), HELD);
    let held = all.len() / 2;
    a.tick(&keys(&[]));
    all.extend(render(proc.as_mut(), TAIL));
    let mono: Vec<f32> = all.chunks(2).map(|c| 0.5 * (c[0] + c[1])).collect();
    Sample { name: p.name.clone(), category: p.category.clone(), mono, held }
}
fn param_vector(p: &bank::Preset) -> Vec<(String, f32)> {
    let patch = p.patch();
    let stacked = patch.data[231] == 1;
    let mut v = Vec::new();
    for prm in spec::PARAMS.iter().filter(|x| x.offset < 256 && !(140..=203).contains(&x.offset) && x.max > 0) {
        v.push((prm.name.to_string(), patch.data[prm.offset] as f32 / prm.max as f32));
        if stacked {
            v.push((format!("B:{}", prm.name), patch.data[1024 + prm.offset] as f32 / prm.max as f32));
        }
    }
    v
}

#[test]
fn the_bank_has_over_a_hundred_purposeful_presets_in_every_category() {
    let b = bank::Bank::factory();
    assert!(b.presets.len() >= 100, "{} presets", b.presets.len());
    for c in &b.categories {
        let n = b.presets.iter().filter(|p| &p.category == c).count();
        assert!(n >= 6, "{c}: only {n}");
    }
    for p in &b.presets {
        assert!(p.purpose.ends_with('.') && p.purpose.chars().count() >= 24, "{}: purpose '{}'", p.name, p.purpose);
        assert!(!p.character.is_empty());
    }
    // A bank with a typo in a parameter name, a value above its maximum or a missing purpose is refused.
    let json = include_str!("../../../assets/presets/prophet.json");
    assert!(bank::Bank::parse(&json.replacen("Filter Cutoff", "Filter Cutof", 1)).is_err());
    assert!(bank::Bank::parse(&json.replace("\"character\"", "\"charactr\"")).is_err());
}

#[test]
fn every_preset_survives_export_and_import_unchanged() {
    for p in &bank::Bank::factory().presets {
        let patch = p.patch();
        let bytes = patch.export(Some((0, 0))).unwrap_or_else(|e| panic!("{}: {e}", p.name));
        let back = patch::import(&bytes).unwrap_or_else(|e| panic!("{}: {e}", p.name));
        assert_eq!(back[0].data[..patch::RAW_LEN], patch.data[..patch::RAW_LEN], "{}", p.name);
        assert_eq!(back[0].name(0), p.name);
    }
}

fn rules(category: &str, f: &Features, _tail: &Features) -> Option<String> {
    let fail = |m: String| Some(m);
    match category {
        "Bass" if f.centroid > 2200.0 => fail(format!("a bass with centroid {:.0} Hz", f.centroid)),
        "Lead" if f.centroid < 300.0 => fail(format!("a lead with centroid {:.0} Hz", f.centroid)),
        "Pad" if f.attack_ms < 60.0 => fail(format!("a pad that attacks in {:.0} ms", f.attack_ms)),
        "Percussion" if f.decay_ms > 1500.0 => fail(format!("a drum that rings for {:.0} ms", f.decay_ms)),
        "Pluck" if f.decay_ms > 2000.0 => fail(format!("a pluck that rings for {:.0} ms", f.decay_ms)),
        "Arpeggio" if f.onsets < 2.0 => fail(format!("an arpeggio with {:.1} onsets a second", f.onsets)),
        "Texture & Drone" if f.activity < 0.9 => fail(format!("a drone that is quiet {:.0}% of the time", (1.0 - f.activity) * 100.0)),
        _ => None,
    }
}

#[test]
fn every_preset_sounds_in_the_level_band_releases_cleanly_and_differs_from_its_neighbours() {
    let b = bank::Bank::factory();
    let samples: Vec<Sample> = b.presets.iter().map(|p| sample_of(p, None)).collect();
    let params: Vec<Vec<(String, f32)>> = b.presets.iter().map(param_vector).collect();
    let v = features::violations(&samples, &params, SR, &Limits { peak_lo: 0.1, ..Limits::SYNTH }, &rules);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

/// `cargo test calibrate_prophet -- --ignored`: sets each preset's Program Volume so that its held peak is 0.30 (or as loud as Program Volume 127 gets it), and writes
/// the bank back. Run it after changing the generator (`gen_prophet.py`); the acceptance test checks the result.
#[test]
#[ignore]
fn calibrate_prophet() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/prophet.json");
    let mut doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let b = bank::Bank::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    for (i, p) in b.presets.iter().enumerate() {
        let mut vol = 100u8;
        let mut peak = 0.0;
        for _ in 0..4 {
            let s = sample_of(p, Some(vol));
            let held = &s.mono[..s.held];
            peak = held.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            if peak < 1e-6 {
                break;
            }
            let next = (vol as f32 * 0.30 / peak).round().clamp(1.0, 127.0) as u8;
            if next == vol {
                break;
            }
            vol = next;
        }
        eprintln!("{:<22} volume {vol:>3} peak {peak:.3}", p.name);
        doc["presets"][i]["edits"]["Program Volume"] = serde_json::json!(vol);
    }
    std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
}

#[test]
fn the_sheet_loads_saves_and_keeps_loudness_alone() {
    let mut a = app_in("sheet");
    let n = bank::Bank::factory().presets.len();
    let entries = a.entries();
    assert_eq!(entries.len(), n + a.programs.len());
    assert!(a.categories().iter().all(|c| entries.iter().any(|e| &e.category == c) || c == SAVED));

    assert!(PresetSource::load(&mut a, 3));
    assert_eq!(a.current(), Some(3));
    assert_eq!(a.state.patch.name(0), entries[3].name);
    a.state.patch.data[22] = a.state.patch.data[22].wrapping_add(1);
    assert_eq!(a.current(), None, "an edit means the preset is no longer the one on the panel");
    assert!(!PresetSource::load(&mut a, 100_000));

    // Starting points are loadable and listed.
    assert!(PresetSource::load(&mut a, n));
    assert_eq!(entries[n].category, STARTING);

    // RANDOM and MUTATE leave the loudness controls alone, change the sound, and stay in range.
    assert!(PresetSource::load(&mut a, 0));
    let (vol, amp, vca) = (a.state.patch.data[28], a.state.patch.data[33], a.state.patch.data[27]);
    let before = a.state.patch;
    for seed in 1..40u64 {
        a.randomize(seed);
        assert_eq!((a.state.patch.data[28], a.state.patch.data[33], a.state.patch.data[27]), (vol, amp, vca));
        assert!(a.state.patch.data[4] >= 1 && a.state.patch.data[22] >= 8);
        a.mutate(seed);
        assert_eq!(a.state.patch.data[28], vol);
    }
    assert_ne!(a.state.patch.data[..256], before.data[..256]);

    // SAVE: a user preset appears in its category, survives a restart, and a bad name is refused.
    assert!(PresetSource::load(&mut a, 0));
    a.state.patch.data[22] = 77;
    assert!(a.save_user("", "Bass").is_err());
    let at = a.save_user("My Bass Test", "Bass").unwrap();
    let e = a.entries();
    assert!(e[at].user && e[at].name == "My Bass Test" && e[at].category == "Bass");
    let again = ProphetApp::with_dirs(Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), Path::new("/tmp/no-rev2-import"), &a.save_dir);
    let e2 = again.entries();
    assert!(e2.iter().any(|x| x.user && x.name == "My Bass Test" && x.category == "Bass"));
    let mut again = again;
    let idx = again.entries().iter().position(|x| x.user && x.name == "My Bass Test").unwrap();
    assert!(PresetSource::load(&mut again, idx));
    assert_eq!(again.state.patch.data[22], 77);

    // INIT is the plain starting program.
    a.init();
    assert_eq!(a.state.patch.data[..256], Patch::default().data[..256]);
    cleanup("sheet");
}
