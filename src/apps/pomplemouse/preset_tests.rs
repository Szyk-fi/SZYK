//! The POMPLEMOUSE factory bank (`assets/presets/pomplemouse.json`, written by `tools/gen_pomplemouse.py`) through the
//! shared acceptance harness: every preset is played through the real audio processor (a chord held, the pattern and
//! arpeggio running, then everything let go) and its tail measured. Also the ignored helpers that dump the control table
//! for the generator and trim each preset's loudness.
use super::engine::*;
use super::params::*;
use super::tests::{mono, rig, Rig, FR, SR};
use super::*;
use crate::presets::features::{self, Limits, Sample};
use crate::presets::{bank::Bank, generic::Generic, store::Store};

const HELD: f32 = 6.0;
const TAIL: f32 = 6.0;

fn kind_json(k: PKind) -> serde_json::Value {
    use serde_json::json;
    match k {
        PKind::Amt => json!({"k": "amt"}),
        PKind::Bi => json!({"k": "bi"}),
        PKind::Pick(l) => json!({"k": "pick", "items": l}),
        PKind::Exp(lo, hi, u) => json!({"k": "exp", "lo": lo, "hi": hi, "unit": u}),
        PKind::Lin(lo, hi, u) => json!({"k": "lin", "lo": lo, "hi": hi, "unit": u}),
        PKind::Time(lo, hi) => json!({"k": "time", "lo": lo, "hi": hi}),
        PKind::Note(lo, hi) => json!({"k": "note", "lo": lo, "hi": hi}),
        PKind::Whole(lo, hi) => json!({"k": "whole", "lo": lo, "hi": hi}),
        PKind::Bits(m) => json!({"k": "bits", "max": m}),
    }
}

/// `PM_DUMP=path cargo test --release pomplemouse::preset_tests::dump_the_control_table -- --ignored`
#[test]
#[ignore]
fn dump_the_control_table() {
    use serde_json::json;
    let Ok(path) = std::env::var("PM_DUMP") else { return };
    let globals: Vec<_> = (0..PAT_NOTE).map(|i| {
        let mut o = kind_json(defs()[i].kind);
        o["label"] = json!(defs()[i].label);
        o["def"] = json!(defs()[i].def);
        o
    }).collect();
    let models: Vec<_> = MODELS.iter().map(|m| {
        let slots: Vec<_> = m.spec.iter().enumerate().map(|(s, p)| {
            let mut o = kind_json(p.kind);
            o["label"] = json!(p.label);
            o["slot"] = json!(s);
            o["def"] = json!(norm_of(p.kind, p.def));
            o
        }).collect();
        json!({"name": m.name, "short": m.short, "voices": m.voices, "slots": slots})
    }).collect();
    let all_defs: Vec<_> = defs().iter().map(|d| json!({"label": d.label, "def": d.def})).collect();
    let text = json!({"globals": globals, "models": models, "defs": all_defs, "pat_note": PAT_NOTE, "pat_flag": PAT_FLAG, "dr_lane": DR_LANE, "dr_acc": DR_ACC, "panel_a": PANEL_A, "panel_b": PANEL_B, "np": NP});
    std::fs::write(path, serde_json::to_string_pretty(&text).unwrap()).unwrap();
}

fn labels() -> Vec<String> {
    rig().a.instance_params().into_iter().map(|p| p.label).collect()
}

/// Plays preset `idx` of `bank`: pads/keys held (a chord for the melodic models, a hit for the drums), the pattern and
/// arpeggio running on the transport, then everything let go and the transport stopped.
fn play(bank: &Bank, idx: usize, secs: (f32, f32)) -> (Vec<f32>, usize, Rig) {
    let mut r = rig();
    let dir = std::env::temp_dir().join(format!("pomplemouse-bank-{}-{idx}", std::process::id()));
    let store = Store::new(dir.clone());
    let mut g = Generic::new(bank.clone(), &store, &mut r.a);
    assert!(g.load(&mut r.a, idx));
    let _ = std::fs::remove_dir_all(dir);
    let notes = chord_for(&r);
    for n in &notes {
        r.key(*n, 100);
    }
    r.start();
    let mut out = Vec::new();
    let run = |r: &mut Rig, s: f32, out: &mut Vec<f32>| {
        for _ in 0..((s * SR / FR as f32) as usize) {
            out.extend(mono(&r.run(1)));
        }
    };
    run(&mut r, secs.0, &mut out);
    let held = out.len();
    for n in &notes {
        r.key(*n, 0);
    }
    r.sh().transport.stop();
    r.sh().transport.end_block(0, SR);
    run(&mut r, secs.1, &mut out);
    (out, held, r)
}

/// What the preset's player would hold: a chord on melodic models, the kick and snare on drum models.
fn chord_for(r: &Rig) -> Vec<u8> {
    let sh = r.sh();
    let m = sh.models();
    let seq = sh.n(S_ON) > 0.5;
    let drums = MODELS[m[0]].arch == Arch::Drum && (sh.n(G_LAYERS) == 0.0 || MODELS[m[1]].arch == Arch::Drum);
    if seq {
        return Vec::new();
    }
    if drums {
        return vec![36, 38];
    }
    let hi = sh.n(G_LAYERS) > 1.0 / 3.0 && pick_of(3, sh.n(G_LAYERS)) == 2;
    let low_model = matches!(m[0], 0 | 3 | 4 | 5);
    let base: u8 = if low_model && !hi { 38 } else { 53 };
    if matches!(m[0], 0 | 3 | 4) { vec![base] } else { vec![base, base + 4, base + 7, base + 12] }
}

#[test]
fn every_pomplemouse_preset_sounds_releases_and_differs() {
    let bank = Bank::for_app("pomplemouse").expect("bank");
    assert!(bank.presets.len() >= 140, "{} presets", bank.presets.len());
    let known = labels();
    for p in &bank.presets {
        for (l, _) in &p.values {
            assert!(known.contains(l), "{}: '{l}' is not a control of the app", p.name);
        }
        assert!(!p.category.is_empty() && !p.character.is_empty() && p.purpose.len() > 12, "{} needs a category, character and purpose", p.name);
    }
    let (mut samples, mut params) = (Vec::new(), Vec::new());
    let mut dump = String::new();
    for (i, pr) in bank.presets.iter().enumerate() {
        let (mono, held, _) = play(&bank, i, (HELD, TAIL));
        let f = features::analyse(&mono[..held], SR);
        dump += &format!("{:28} {:10} peak {:.3} cen {:6.0} att {:5.0} act {:.2} low {:.2} on {:.1}\n", pr.name, pr.category, f.peak, f.centroid, f.attack_ms, f.activity, f.low_ratio, f.onsets);
        samples.push(Sample { name: pr.name.clone(), category: pr.category.clone(), mono, held });
        let mut all = bank.init.clone();
        for (l, v) in &pr.values {
            match all.iter_mut().find(|(k, _)| k == l) {
                Some(e) => e.1 = *v,
                None => all.push((l.clone(), *v)),
            }
        }
        params.push(all);
    }
    if let Ok(p) = std::env::var("PRESET_DUMP") {
        std::fs::write(p, &dump).unwrap();
    }
    let lim = Limits { peak_lo: 0.15, peak_hi: 0.9, ..Limits::SYNTH };
    let v = features::violations(&samples, &params, SR, &lim, &|_, _, _| None);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

#[test]
fn the_bank_covers_every_model_and_the_signature_sounds() {
    let bank = Bank::for_app("pomplemouse").expect("bank");
    let mut per_model = [0usize; N_MODELS];
    let mut songs = 0;
    for p in &bank.presets {
        let get = |l: &str| p.values.iter().find(|(k, _)| k == l).map(|v| v.1).or_else(|| bank.init.iter().find(|(k, _)| k == l).map(|v| v.1)).unwrap_or(0.0);
        per_model[pick_of(N_MODELS, get("A Model"))] += 1;
        if pick_of(LAYER_MODES.len(), get("Layers")) > 0 {
            per_model[pick_of(N_MODELS, get("B Model"))] += 1;
        }
        if p.category == "Songs" {
            songs += 1;
            assert!(get("Seq") > 0.5 || get("Arp Mode") > 0.0, "{}: a song has a pattern or an arpeggio", p.name);
        }
    }
    for (m, n) in per_model.iter().enumerate() {
        assert!(*n >= 6, "{} has only {n} presets", MODELS[m].name);
    }
    assert!(songs >= 8, "{songs} songs");
    let names: Vec<String> = bank.presets.iter().map(|p| p.name.to_lowercase()).collect();
    for banned in ["moog", "roland", "korg", "prophet", "juno", "minimoog", "sh-101", "ms-20", "808", "909", "octave", "elektron", "teenage", "op-1", "space echo", "french 79", "79"] {
        assert!(!names.iter().any(|n| n.contains(banned)), "a preset name contains '{banned}'");
    }
    let mut u = names.clone();
    u.sort();
    u.dedup();
    assert_eq!(u.len(), names.len(), "names are unique");
}

/// `PM_TRIM=1 cargo test --release pomplemouse::preset_tests::trim_the_levels -- --ignored --nocapture` prints the master
/// each preset needs for a held peak of 0.5, as `name<TAB>master`; the generator reads it back.
#[test]
#[ignore]
fn trim_the_levels() {
    let Ok(path) = std::env::var("PM_TRIM") else { return };
    let bank = Bank::for_app("pomplemouse").expect("bank");
    let mut out = String::new();
    for (i, pr) in bank.presets.iter().enumerate() {
        let (mono, held, r) = play(&bank, i, (HELD, 0.5));
        let pk = mono[..held].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let master = r.sh().n(G_MASTER);
        // the master is quadratic in its position (gain = 2 m^2); the limiter and sweep follow it, so iterate in the generator
        let want = if pk > 0.9 { master * 0.4 } else if pk > 1e-4 { master * (0.5 / pk).sqrt() } else { master };
        out += &format!("{}\t{:.4}\t{:.3}\n", pr.name, want.clamp(0.05, 1.0), pk);
    }
    std::fs::write(path, out).unwrap();
}

/// `PM_SHOTS=/dir cargo test --release --bin portamax-sim pomplemouse::preset_tests::render_pomplemouse_pictures -- --ignored`
/// renders the 800x480 screens with real presets playing (the reel, meters and pump curve are live).
#[test]
#[ignore]
fn render_pomplemouse_pictures() {
    use super::ui::View;
    let dir = std::path::PathBuf::from(std::env::var("PM_SHOTS").unwrap_or_else(|_| "/tmp/pomple-shots".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let bank = Bank::for_app("pomplemouse").expect("bank");
    let ix = |n: &str| bank.presets.iter().position(|p| p.name == n).unwrap_or_else(|| panic!("no preset {n}"));
    let save = |name: &str, px: &[u8]| {
        let f = std::fs::File::create(dir.join(format!("pomple-{name}.png"))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), 800, 480);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(px).unwrap();
    };
    let shot = |name: &str, preset: &str, view: View, sub: usize, secs: f32, r: &mut Rig| {
        let store = Store::new(std::env::temp_dir().join(format!("pomple-shot-{}-{name}", std::process::id())));
        let mut g = Generic::new(bank.clone(), &store, &mut r.a);
        assert!(g.load(&mut r.a, ix(preset)));
        let notes = chord_for(r);
        for n in &notes {
            r.key(*n, 100);
        }
        r.start();
        r.a.ui.view = view;
        let i = r.a.ui.sub_ix();
        r.a.ui.sub[i] = sub;
        for _ in 0..((secs * 60.0) as usize) {
            for n in &notes {
                r.key(*n, 100); // the app's tick follows the (empty) pads, so hold the chord every frame
            }
            let _ = r.run(((SR / 60.0) / FR as f32).ceil() as usize);
            r.a.tick(&Input::default());
            r.a.paint();
        }
        if let SlintExtra::Screen(s) = r.a.slint_extra() {
            save(name, &s.frame_rgba);
        }
        for n in &notes {
            r.key(*n, 0);
        }
    };
    let mut r = rig();
    shot("models", "Sunset Pad", View::Models, 0, 1.5, &mut r);
    let mut r = rig();
    shot("panel-mono", "Fat Detuned Saw", View::Panel, 0, 1.5, &mut r);
    let mut r = rig();
    shot("panel-poly", "Wobbling Strings", View::Panel, 0, 1.5, &mut r);
    let mut r = rig();
    shot("panel-drums", "Boom Kit", View::Panel, 0, 1.0, &mut r);
    let mut r = rig();
    shot("arp", "Glassy Arp", View::Arp, 0, 3.0, &mut r);
    let mut r = rig();
    shot("seq-notes", "Grapefruit House", View::Seq, 0, 3.0, &mut r);
    let mut r = rig();
    shot("seq-drums", "Sunset Drive", View::Seq, 1, 3.0, &mut r);
    let mut r = rig();
    shot("fx-tape", "Tape Lounge", View::Fx, 0, 4.0, &mut r);
    let mut r = rig();
    shot("fx-space", "Wide Ensemble", View::Fx, 1, 2.0, &mut r);
    let mut r = rig();
    shot("fx-master", "Late Pump", View::Fx, 2, 4.0, &mut r);
    // scenes: eight different presets stored in the pads, then the page
    let mut r = rig();
    for (i, n) in ["Sunset Drive", "Velvet Night", "Glass Chase", "Warm Piano", "Pocket Parade", "Robot Voice", "Dream Machine", "Boom Kit"].iter().enumerate() {
        let store = Store::new(std::env::temp_dir().join(format!("pomple-scn-{}-{i}", std::process::id())));
        let mut g = Generic::new(bank.clone(), &store, &mut r.a);
        assert!(g.load(&mut r.a, ix(n)));
        r.a.store_scene(i);
    }
    shot("scenes", "Dream Machine", View::Scenes, 0, 3.0, &mut r);
    let mut r = rig();
    shot("playing", "Neon Rain", View::Seq, 0, 4.0, &mut r);
}
