//! The SYLPH factory bank through the shared acceptance harness: every preset is sung (key 60 held, then let go)
//! through the real audio processor. A preset that carries a phrase also sings it by itself; letting go there means
//! turning the Phrase dial to Off, which is what a player does to stop it.
use super::*;
use crate::presets::features::{self, Limits, Sample};
use crate::presets::{bank::Bank, generic::Generic, store::Store};

const SR: f32 = 48_000.0;

fn app() -> SylphApp {
    SylphApp::new(None, Clock::shared(), Arc::new(AtomicF32::new(1.0)), Arc::new(crate::modbus::ModBus::new()))
}
const HELD: f32 = 2.5;
const TAIL: f32 = 1.8;

fn play(a: &mut SylphApp) -> (Vec<f32>, usize) {
    let mut p = a.audio_processor().unwrap();
    let mut out = Vec::new();
    let mut run = |p: &mut Box<dyn AudioProcessor>, secs: f32, out: &mut Vec<f32>| {
        for _ in 0..((secs * SR / 512.0) as usize) {
            let mut buf = vec![0.0f32; 1024];
            p.process(&mut buf, 2, SR);
            out.extend(buf.iter().step_by(2));
        }
    };
    let mut input = Input::default();
    input.midi_keys.0[60] = 100;
    a.tick(&input);
    run(&mut p, HELD, &mut out);
    let held = out.len();
    a.tick(&Input::default());
    a.set_ctl(C_PHRASE, 0.0);
    run(&mut p, TAIL, &mut out);
    (out, held)
}

#[test]
fn every_sylph_preset_sounds_releases_and_differs() {
    let bank = Bank::for_app("sylph").expect("bank");
    assert!(bank.presets.len() >= 40, "{} presets", bank.presets.len());
    let labels: Vec<String> = app().instance_params().into_iter().map(|p| p.label).collect();
    for p in &bank.presets {
        for (l, _) in &p.values {
            assert!(labels.contains(l), "{}: '{l}' is not a control of the app", p.name);
        }
        assert!(!p.category.is_empty() && !p.character.is_empty() && p.purpose.len() > 12, "{} needs a category, character and purpose", p.name);
    }
    let (mut samples, mut params) = (Vec::new(), Vec::new());
    let mut dump = String::new();
    for (i, pr) in bank.presets.iter().enumerate() {
        let mut a = app();
        let dir = std::env::temp_dir().join(format!("sylph-bank-{}-{i}", std::process::id()));
        let store = Store::new(dir.clone());
        let mut g = Generic::new(bank.clone(), &store, &mut a);
        assert!(g.load(&mut a, i));
        let (mono, held) = play(&mut a);
        let f = features::analyse(&mono[..held], SR);
        dump += &format!("{:24} {:10} peak {:.3} cen {:6.0} att {:5.0} act {:.2} low {:.2}\n", pr.name, pr.category, f.peak, f.centroid, f.attack_ms, f.activity, f.low_ratio);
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
    let lim = Limits { peak_lo: 0.1, peak_hi: 0.9, ..Limits::SYNTH };
    let v = features::violations(&samples, &params, SR, &lim, &|_, _, _| None);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}
