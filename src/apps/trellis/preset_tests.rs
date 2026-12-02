//! The Trellis factory bank through the shared acceptance harness: every preset is played (key 60, held, then
//! released) through the real audio processor.
use super::*;
use crate::presets::features::{self, Features, Limits, Sample};
use crate::presets::{bank::Bank, generic::Generic, store::Store};

const SR: f32 = 48_000.0;
const HELD: f32 = 2.0;
const TAIL: f32 = 1.8;

fn fresh() -> Trellis {
    let mut t = Trellis::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), None, Clock::shared());
    t.slide = None;
    t
}

fn play(a: &mut Trellis) -> (Vec<f32>, usize) {
    let mut p = a.audio_processor().unwrap();
    let mut keys = |v: u8| {
        let mut input = Input::default();
        input.midi_keys.0[60] = v;
        a.tick(&input);
    };
    let mut out = Vec::new();
    let run = |p: &mut Box<dyn AudioProcessor>, secs: f32, out: &mut Vec<f32>| {
        let blocks = (secs * SR / 512.0) as usize;
        for _ in 0..blocks {
            let mut buf = vec![0.0f32; 1024];
            p.process(&mut buf, 2, SR);
            out.extend(buf.iter().step_by(2));
        }
    };
    keys(100);
    run(&mut p, HELD, &mut out);
    let held = out.len();
    keys(0);
    run(&mut p, TAIL, &mut out);
    (out, held)
}

fn rule(cat: &str, f: &Features, _tail: &Features) -> Option<String> {
    let bad = |m: String| Some(m);
    match cat {
        "Pad" | "Strings" if f.attack_ms < 40.0 && !(f.onsets >= 2.0) => bad(format!("a pad or string tone attacks in {:.0} ms (needs >= 40)", f.attack_ms)),
        "Pluck" | "Bells" if f.onsets < 2.0 && f.decay_ms > 1400.0 => bad(format!("plucked sounds die away (decay {:.0} ms)", f.decay_ms)),
        "Organ" if f.activity < 0.9 => bad(format!("an organ sustains (activity {:.2})", f.activity)),
        "Arp" | "Rhythm" if f.onsets < 2.0 => bad(format!("rhythmic presets repeat (onsets {:.1}/s)", f.onsets)),
        "Texture" if f.activity < 0.9 => bad(format!("a texture is always on (activity {:.2})", f.activity)),
        "Bass Band" if f.low_ratio < 0.12 => bad(format!("a bass band has low energy (low ratio {:.2})", f.low_ratio)),
        _ => None,
    }
}

#[test]
fn every_trellis_preset_sounds_releases_and_differs() {
    let bank = Bank::for_app("trellis").expect("bank");
    assert!(bank.presets.len() >= 100, "{} presets", bank.presets.len());
    let labels: Vec<String> = fresh().instance_params().into_iter().map(|p| p.label).collect();
    for p in &bank.presets {
        for (l, _) in &p.values {
            assert!(labels.contains(l), "{}: '{l}' is not a control of the app", p.name);
        }
    }
    for (l, _) in &bank.init {
        assert!(labels.contains(l), "init: '{l}' is not a control of the app");
    }
    let (mut samples, mut params) = (Vec::new(), Vec::new());
    let mut dump = String::new();
    for (i, pr) in bank.presets.iter().enumerate() {
        let mut a = fresh();
        let dir = std::env::temp_dir().join(format!("trellis-bank-{}-{i}", std::process::id()));
        let store = Store::new(dir.clone());
        let mut g = Generic::new(bank.clone(), &store, &mut a);
        assert!(g.load(&mut a, i));
        let (mono, held) = play(&mut a);
        let f = features::analyse(&mono[..held], SR);
        dump += &format!("{:24} {:14} peak {:.3} cen {:6.0} att {:5.0} dec {:5.0} ons {:4.1} act {:.2} low {:.2}\n", pr.name, pr.category, f.peak, f.centroid, f.attack_ms, f.decay_ms, f.onsets, f.activity, f.low_ratio);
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
    let v = features::violations(&samples, &params, SR, &lim, &rule);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}
