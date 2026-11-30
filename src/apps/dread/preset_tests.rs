//! The Dread factory bank through the shared acceptance harness: every preset is played (a note chosen for its
//! category, held, then released) through the real audio processor and must sound, stay at a sane level, fall silent
//! after the release and differ from the others of its category. Latched drones are released the way a player does
//! (the key again) and the three freezes are switched off at the release.
use super::*;
use crate::presets::features::{self, Features, Limits, Sample};
use crate::presets::{bank::Bank, generic::Generic, store::Store};

const SR: f32 = 48_000.0;
const HELD: f32 = 4.0;
const TAIL: f32 = 12.0;

pub(super) fn fresh() -> DreadApp {
    DreadApp::new(Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None, Clock::shared())
}

/// What the player holds: one note for most, a fifth and an octave for the arpeggios (an arpeggio needs a chord).
fn notes_for(cat: &str) -> Vec<u8> {
    match cat {
        "Drone" | "Bass" | "Impact" => vec![36],
        "Pad" | "Texture" => vec![48],
        "Arp" | "Pulse" => vec![48, 55, 60],
        "Choir" => vec![55],
        _ => vec![60],
    }
}

fn play(a: &mut DreadApp, notes: &[u8]) -> (Vec<f32>, usize) {
    let mut p = a.audio_processor().unwrap();
    let key = |a: &mut DreadApp, v: u8| {
        let mut input = Input::default();
        for n in notes {
            input.midi_keys.0[*n as usize] = v;
        }
        a.tick(&input);
    };
    let run = |p: &mut Box<dyn AudioProcessor>, secs: f32, out: &mut Vec<f32>| {
        let blocks = (secs * SR / 512.0) as usize;
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..blocks {
            p.process(&mut buf, 2, SR);
            out.extend(buf.iter().step_by(2));
        }
    };
    let drone = a.sh.pick(ix(P::Mode)) == 3;
    let mut out = Vec::new();
    key(a, 100);
    run(&mut p, HELD, &mut out);
    let held = out.len();
    key(a, 0);
    if drone {
        // a latched drone lets go on the second press of its key
        key(a, 100);
        key(a, 0);
    }
    for f in [P::HallFreeze, P::AbyssFreeze, P::SpecFreeze] {
        a.sh.set(ix(f), 0.0);
    }
    run(&mut p, TAIL, &mut out);
    (out, held)
}

fn rule(cat: &str, f: &Features, _tail: &Features) -> Option<String> {
    let bad = |m: String| Some(m);
    match cat {
        "Drone" if f.activity < 0.85 => bad(format!("a drone is always on (activity {:.2})", f.activity)),
        "Drone" | "Bass" | "Impact" if f.low_ratio < 0.2 => bad(format!("low energy {:.2} is too thin for the category", f.low_ratio)),
        "Pad" | "Choir" if f.attack_ms < 30.0 => bad(format!("a pad or choir attacks in {:.0} ms (needs >= 30)", f.attack_ms)),
        "Texture" if f.activity < 0.7 => bad(format!("a texture is always on (activity {:.2})", f.activity)),
        "Arp" if f.onsets < 1.0 => bad(format!("an arpeggio repeats (onsets {:.1}/s)", f.onsets)),
        "Impact" if f.attack_ms > 150.0 => bad(format!("an impact hits at once (attack {:.0} ms)", f.attack_ms)),
        "Lead" if f.centroid < 300.0 => bad(format!("a lead has body above the lows (centroid {:.0} Hz)", f.centroid)),
        _ => None,
    }
}

#[test]
fn every_dread_preset_sounds_releases_and_differs() {
    let bank = Bank::for_app("dread").expect("bank");
    assert!(bank.presets.len() >= 285, "{} presets", bank.presets.len());
    let labels: Vec<String> = fresh().instance_params().into_iter().map(|p| p.label).filter(|l| index_of(l).is_some()).collect();
    for p in &bank.presets {
        for (l, _) in &p.values {
            assert!(labels.contains(l), "{}: '{l}' is not a control of the app", p.name);
        }
    }
    for (l, _) in &bank.init {
        assert!(labels.contains(l), "init: '{l}' is not a control of the app");
    }
    assert_eq!(bank.init.len(), labels.len(), "init must name every control, or a preset inherits the last one");
    let only = std::env::var("DREAD_ONLY").ok();
    let (mut samples, mut params) = (Vec::new(), Vec::new());
    let mut dump = String::new();
    for (i, pr) in bank.presets.iter().enumerate() {
        if only.as_deref().is_some_and(|o| !pr.name.contains(o) && pr.category != o) {
            continue;
        }
        let mut a = fresh();
        let dir = std::env::temp_dir().join(format!("dread-bank-{}-{i}", std::process::id()));
        let store = Store::new(dir.clone());
        let mut g = Generic::new(bank.clone(), &store, &mut a);
        assert!(g.load(&mut a, i));
        let (mono, held) = play(&mut a, &notes_for(&pr.category));
        let f = features::analyse(&mono[..held], SR);
        dump += &format!("{:22} {:8} peak {:.3} cen {:6.0} att {:5.0} dec {:5.0} ons {:4.1} act {:.2} low {:.2}\n", pr.name, pr.category, f.peak, f.centroid, f.attack_ms, f.decay_ms, f.onsets, f.activity, f.low_ratio);
        samples.push(Sample { name: pr.name.clone(), category: pr.category.clone(), mono, held });
        let mut all = bank.init.clone();
        for (l, v) in &pr.values {
            match all.iter_mut().find(|(k, _)| k == l) {
                Some(e) => e.1 = *v,
                None => all.push((l.clone(), *v)),
            }
        }
        params.push(all);
        let _ = std::fs::remove_dir_all(dir);
    }
    if let Ok(p) = std::env::var("PRESET_DUMP") {
        std::fs::write(p, &dump).unwrap();
    }
    if let Ok(p) = std::env::var("PRESET_REPORT") {
        std::fs::write(p, features::report(&samples, SR)).unwrap();
    }
    // the output gain is Level² (it was Level² x 2 and pinned the limiter), so a thin, quiet preset sits near half its
    // old peak: 0.05 still catches a silent one
    let lim = Limits { peak_lo: 0.05, peak_hi: 0.9, ..Limits::SYNTH };
    let v = features::violations(&samples, &params, SR, &lim, &rule);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

#[test]
fn the_bank_covers_every_category_and_names_are_original_and_short() {
    let bank = Bank::for_app("dread").expect("bank");
    for c in ["Drone", "Bass", "Pad", "Lead", "Impact", "Texture", "Choir", "Arp"] {
        let n = bank.presets.iter().filter(|p| p.category == c).count();
        assert!(n >= 15, "{c}: {n} presets");
    }
    for c in ["Pulse", "Noir"] {
        let n = bank.presets.iter().filter(|p| p.category == c).count();
        assert!(n >= 12, "{c}: {n} presets");
    }
    for p in &bank.presets {
        assert!(p.name.len() <= 24 && !p.purpose.is_empty(), "{}", p.name);
    }
}
