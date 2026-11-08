//! The Analog Drums factory bank through the shared acceptance harness: every preset plays the same one-bar beat
//! (all sixteen voices) through the real audio processor, then a tail.
use super::*;
use crate::presets::features::{self, Limits, Sample};
use crate::presets::{bank::Bank, generic::Generic, store::Store};

const SR: f32 = 48_000.0;
const STEP: usize = 6_000;
const BEAT: [&[usize]; 16] = [&[0, 7], &[2], &[7, 10], &[14], &[1, 6, 7], &[3], &[7, 11], &[5], &[0, 7], &[4], &[8], &[12], &[1, 6, 7], &[13], &[7, 15], &[9]];

fn rig() -> (DrumApp, DrumProcessor, Arc<Clock>) {
    let clock = Arc::new(Clock::new());
    let mut app = DrumApp::new(Arc::clone(&clock), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()), Some(Arc::new(NoteBus::new())));
    for p in 0..PATTERNS {
        app.sh.clear_pattern(p);
    }
    let proc = DrumProcessor::new(app.wiring.take().unwrap());
    app.clock.set_mode(TransportMode::Follow);
    (app, proc, clock)
}

fn run(proc: &mut DrumProcessor, clock: &Clock, frames: usize, out: &mut Vec<f32>) {
    let mut buf = vec![0.0f32; frames * 2];
    proc.process_block(&mut buf, 2, SR);
    clock.end_block(frames, SR);
    out.extend(buf.chunks(2).map(|f| f[0]));
}

fn play_beat(app: &DrumApp, proc: &mut DrumProcessor, clock: &Clock) -> (Vec<f32>, usize) {
    let mut out = Vec::new();
    for step in BEAT {
        for &v in step {
            app.sh.hit(v, 1.0, false, false);
        }
        run(proc, clock, STEP, &mut out);
    }
    let held = out.len();
    for _ in 0..32 {
        run(proc, clock, STEP, &mut out);
    }
    (out, held)
}

/// Every label a bank may use for a kit: Kit, the master section, and the kit's own voice names.
fn label_ok(kit: usize, l: &str) -> bool {
    if l == "Kit" || GLOBALS.contains(&l) {
        return true;
    }
    let k = kits::Kit::from_index(kit);
    (0..VOICES).any(|v| {
        let s = kits::short(k, v);
        (1..=DIALS).any(|d| l == format!("{s} dial {d}")) || l == format!("{s} pan") || l == format!("{s} mute") || l == format!("{s} solo")
    })
}

#[test]
fn every_drum_preset_sounds_releases_and_differs() {
    let bank = Bank::for_app("analog_drums").expect("bank");
    assert!(bank.presets.len() >= 100, "{} presets", bank.presets.len());
    let (mut samples, mut params) = (Vec::new(), Vec::new());
    let mut dump = String::new();
    for (i, pr) in bank.presets.iter().enumerate() {
        let kit = (pr.values.iter().find(|(l, _)| l == "Kit").map(|(_, v)| *v).expect("every preset names its kit") * 5.0).round() as usize;
        for (l, _) in &pr.values {
            assert!(label_ok(kit, l), "{}: '{l}' is not a control of kit {kit}", pr.name);
        }
        let (mut app, mut proc, clock) = rig();
        let dir = std::env::temp_dir().join(format!("drums-bank-{}-{i}", std::process::id()));
        let store = Store::new(dir.clone());
        let mut g = Generic::new(bank.clone(), &store, &mut app);
        assert!(g.load(&mut app, i));
        let (mono, held) = play_beat(&app, &mut proc, &clock);
        let f = features::analyse(&mono[..held], SR);
        dump += &format!("{:24} {:20} peak {:.3} cen {:6.0} ons {:4.1} low {:.2} flat {:.2} rms {:.3}\n", pr.name, pr.category, f.peak, f.centroid, f.onsets, f.low_ratio, f.flatness, f.rms);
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
    let lim = Limits { peak_lo: 0.1, peak_hi: 1.001, ..Limits::SYNTH };
    let rule = |cat: &str, f: &features::Features, _t: &features::Features| -> Option<String> {
        match cat {
            "Utility" => None,
            _ if f.rms < 0.10 || f.rms > 0.45 => Some(format!("loudness out of band (rms {:.3}, wanted 0.10..0.45)", f.rms)),
            _ => None,
        }
    };
    let v = features::violations(&samples, &params, SR, &lim, &rule);
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}
