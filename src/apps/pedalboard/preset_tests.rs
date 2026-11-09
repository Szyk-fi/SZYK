//! The Pedalboard factory chains through the shared acceptance harness. Each board is loaded into a fresh app and the
//! synthesised guitar (the board's demo input) is played through the real audio processor for HELD seconds; then the
//! input stops and the board rings out for TAIL seconds. A bare board (no pedals) is the dry reference.
use super::*;
use crate::app::PresetSource;
use crate::presets::features::{self, Features, Limits, Sample};
use std::sync::atomic::AtomicUsize;

static N: AtomicUsize = AtomicUsize::new(0);
const SR: f32 = 48_000.0;
const HELD: f32 = 6.0;
const TAIL: f32 = 6.0;

fn fresh() -> (PedalboardApp, Box<dyn AudioProcessor>) {
    let dir = std::env::temp_dir().join(format!("pedalboard-presets-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let mut app = PedalboardApp::new(Arc::new(ModBus::new()), Arc::new(MixerBus::new()), Arc::new(AudioBus::new()), dir);
    app.pre.init();
    let p = app.audio_processor().expect("the processor");
    (app, p)
}

fn run(p: &mut Box<dyn AudioProcessor>, secs: f32, out: &mut Vec<f32>) {
    let mut buf = vec![0.0f32; 1024];
    for _ in 0..((secs * SR / 512.0) as usize) {
        buf.fill(0.0);
        p.process(&mut buf, 2, SR);
        out.extend(buf.iter().step_by(2));
    }
}

/// Plays the riff for HELD seconds with the board in place, then silence for TAIL seconds.
fn play(app: &PedalboardApp, p: &mut Box<dyn AudioProcessor>) -> (Vec<f32>, usize) {
    let mut out = Vec::new();
    // a second of silence first: the output gain and the pedals settle as they do in use (a new board fades in)
    run(p, 1.0, &mut out);
    out.clear();
    app.sh.demo.store(true, Ordering::Relaxed);
    app.sh.restart_demo.store(true, Ordering::Relaxed);
    run(p, HELD, &mut out);
    let held = out.len();
    app.sh.demo.store(false, Ordering::Relaxed);
    run(p, TAIL, &mut out);
    (out, held)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn rule(cat: &str, f: &Features, _tail: &Features) -> Option<String> {
    if f.rms < 0.02 {
        return Some(format!("{cat}: too quiet to use (rms {:.3})", f.rms));
    }
    if f.peak / f.rms > 20.0 {
        return Some(format!("{cat}: all spike and no body (peak/rms {:.1})", f.peak / f.rms));
    }
    None
}

#[test]
fn bank_resolves_every_pedal_and_control() {
    let items = presets::factory_items();
    let raw: serde_json::Value = serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/presets/pedalboard.json"))).unwrap();
    let n = raw["presets"].as_array().unwrap().len();
    assert_eq!(items.len(), n, "{} of {n} bank entries do not resolve to real pedals and controls", n - items.len());
    assert!(items.len() >= 150);
    for it in &items {
        assert!(it.entry.name.chars().count() <= 24 && it.entry.purpose.chars().count() >= 12, "{}", it.entry.name);
    }
}

#[test]
fn user_presets_load_save_and_survive_a_restart() {
    let (mut app, _p) = fresh();
    let n0 = app.pre.entries().len();
    assert!(app.pre.load(3));
    assert_eq!(app.pre.current(), Some(3), "the loaded preset is the one on the panel");
    let i = app.pre.save_user("My Board", "User").unwrap();
    assert_eq!(i, n0);
    assert_eq!(app.pre.entries().len(), n0 + 1);
    assert!(app.pre.entries()[i].user);
    let dir = app.dir.clone();
    let again = presets::PedPresets::new(app.sh.clone(), dir);
    assert_eq!(again.entries().len(), n0 + 1);
    assert_eq!(again.entries()[n0].name, "My Board");
    app.pre.mutate(7);
    assert_eq!(app.pre.current(), None, "an edited board is no longer the preset");
    app.pre.randomize(11);
    app.pre.init();
    assert!(Scene::capture(&app.sh, "").slots.iter().all(|s| s.is_none()));
}

#[test]
fn every_pedalboard_preset_sounds_rings_out_and_differs() {
    let items = presets::factory_items();
    assert!(items.len() >= 150, "{} presets", items.len());
    // dry reference: the demo through an empty board
    let (dry_app, mut dp) = fresh();
    let (dry, _) = play(&dry_app, &mut dp);
    let dry_rms = rms(&dry[..(HELD * SR) as usize]);
    assert!(dry_rms > 0.01, "the demo input is silent");

    let (mut samples, mut params) = (Vec::new(), Vec::new());
    let mut dump = String::new();
    let mut extra: Vec<String> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let (mut app, mut p) = fresh();
        assert!(app.pre.load(i));
        let (mono, held) = play(&app, &mut p);
        let f = features::analyse(&mono[..held], SR);
        let tail_early = rms(&mono[held..held + (2.0 * SR) as usize]) / f.rms.max(1e-6);
        let diff = {
            let n = held.min(dry.len());
            let d: f32 = (0..n).map(|k| (mono[k] - dry[k]).powi(2)).sum::<f32>() / n as f32;
            d.sqrt() / dry_rms
        };
        dump += &format!("{:24} {:13} peak {:.3} rms {:.3} cen {:6.0} flat {:.2} diff {:.2} tail2s {:.2}\n", it.entry.name, it.entry.category, f.peak, f.rms, f.centroid, f.flatness, diff, tail_early);
        let min_diff = if it.entry.category == "Looper & Utility" { 0.015 } else { 0.05 };
        if diff < min_diff {
            extra.push(format!("{}: barely differs from the dry input (diff {:.3} < {min_diff})", it.entry.name, diff));
        }
        if matches!(it.entry.category.as_str(), "Ambient & Worship" | "Shoegaze & Post-Rock") && tail_early < 0.03 {
            extra.push(format!("{}: a {} preset leaves no tail (2 s after the input stops: {:.3} of the held level)", it.entry.name, it.entry.category, tail_early));
        }
        let mut pv: Vec<(String, f32)> = Vec::new();
        for s in it.scene.slots.iter().flatten() {
            let def = all()[by_id(&s.id).unwrap()];
            pv.push((format!("{}.on", s.id), if s.bypass { 0.0 } else { 1.0 }));
            for (j, c) in def.ctls.iter().enumerate() {
                pv.push((format!("{}.{}", s.id, c.name), s.v[j]));
            }
        }
        params.push(pv);
        samples.push(Sample { name: it.entry.name.clone(), category: it.entry.category.clone(), mono, held });
    }
    if let Ok(path) = std::env::var("PED_DUMP") {
        let _ = std::fs::write(path, &dump);
    }
    let lim = Limits { peak_lo: 0.04, peak_hi: 0.95, release_ratio: 0.5, min_param: 0.02, min_audio: 0.08 };
    let mut v = features::violations(&samples, &params, SR, &lim, &rule);
    v.extend(extra);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

/// The same riff played softly (input gain well down) and hot (well up): every board must stay finite and bounded,
/// must not be dead when played softly, and must settle after the input stops, even with the guitar driven hard.
#[test]
fn every_pedalboard_preset_copes_with_soft_and_hot_playing() {
    let items = presets::factory_items();
    let mut v: Vec<String> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        for (label, norm) in [("soft", 0.2f32), ("hot", 0.8f32)] {
            let (mut app, mut p) = fresh();
            assert!(app.pre.load(i));
            app.sh.in_norm.set(norm);
            let mut out = Vec::new();
            run(&mut p, 1.0, &mut out);
            out.clear();
            app.sh.demo.store(true, Ordering::Relaxed);
            app.sh.restart_demo.store(true, Ordering::Relaxed);
            run(&mut p, 3.0, &mut out);
            let held = out.len();
            app.sh.demo.store(false, Ordering::Relaxed);
            run(&mut p, 5.0, &mut out);
            let name = &it.entry.name;
            if out.iter().any(|x| !x.is_finite()) {
                v.push(format!("{name}: {label} input gives non-finite samples"));
                continue;
            }
            let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            let held_rms = rms(&out[..held]);
            let end_rms = rms(&out[out.len() - SR as usize..]);
            if peak > 2.0 {
                v.push(format!("{name}: {label} input peaks at {peak:.2}"));
            }
            if label == "soft" && held_rms < 0.003 {
                v.push(format!("{name}: dead when played softly (rms {held_rms:.4})"));
            }
            if end_rms > 0.5 * held_rms.max(0.01) {
                v.push(format!("{name}: {label} input does not settle (last second rms {end_rms:.3} vs held {held_rms:.3})"));
            }
        }
    }
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}
