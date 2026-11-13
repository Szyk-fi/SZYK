//! The Clouds factory bank (`assets/presets/clouds.json`): every preset is played through the real granulator with three
//! inputs (a plucked riff, two noise bursts, a sustained chord), then silence, and held to the harness
//! (`presets::granular_harness`, docs/PRESETS.md). `PRESET_BANK_FILE=candidates.json cargo test clouds::preset_tests` tests a candidate bank.
use super::*;
use crate::presets::features::Limits;
use crate::presets::granular_harness as h;

fn new_app() -> CloudsApp {
    crate::test_rng::isolate();
    CloudsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(6.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}

fn render(pv: &[(String, f32)], input: &[f32]) -> Vec<f32> {
    crate::test_rng::isolate();
    let bus = Arc::new(AudioBus::new());
    let src = bus.register("Src");
    let mut app = CloudsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(6.0)), Arc::new(ModBus::new()), Arc::clone(&bus), Arc::new(MixerBus::new()));
    app.params.input_levels[0].set(1.0);
    app.restore_params(&h::params_of(pv));
    let mut p = app.audio_processor().unwrap();
    let mut buf = vec![0.0f32; h::BLOCK * 2];
    let mut out = Vec::with_capacity(h::total());
    for b in 0..(h::total() / h::BLOCK) {
        let s = b * h::BLOCK;
        *src.lock().unwrap() = (0..h::BLOCK).map(|i| input.get(s + i).copied().unwrap_or(0.0)).collect();
        p.process(&mut buf, 2, h::SR);
        out.extend(buf.chunks(2).map(|f| (f[0] + f[1]) * 0.5));
    }
    out
}

fn rule(cat: &str, m: &h::M) -> Option<String> {
    let wet = (m.diff[0] + m.diff[2]) * 0.5;
    if cat != "Utility" && wet < 0.2 {
        return Some(format!("barely changes the input (difference {wet:.2})"));
    }
    let drift = |i: usize| (m.f[i].centroid / m.dry[i].centroid.max(1.0) - 1.0).abs();
    match cat {
        "Reverb Wash" | "Oliverb" if m.tail[2] < 0.06 => Some(format!("a reverb that leaves no tail after the chord stops ({:.2})", m.tail[2])),
        "Stretch & Freeze" if m.tail[2] < 0.1 => Some(format!("a stretch that does not hold on after the chord stops ({:.2})", m.tail[2])),
        "Looping Delay" if m.onsets_burst < 3.0 => Some(format!("no repeats of the noise bursts ({:.1} onsets, the dry input has 2)", m.onsets_burst)),
        "Rhythmic" if m.onsets_burst < 4.0 => Some(format!("not rhythmic: {:.1} onsets on the two noise bursts (the dry input has 2)", m.onsets_burst)),
        "Pitch Shift" if drift(2) < 0.1 => Some(format!("the chord's centroid moved only {:.0} %", drift(2) * 100.0)),
        "Spectral" | "Spectral Cloud" if m.f[2].flatness < m.dry[2].flatness + 0.01 && drift(2) < 0.1 => Some("a spectral preset that leaves the chord's spectrum as it was".into()),
        "Grain Cloud" | "Reverse Grains" if m.f[2].activity < 0.6 => Some(format!("a grain cloud that is quiet {:.0} % of the time on a held chord", (1.0 - m.f[2].activity) * 100.0)),
        "Resonestor" if drift(2) < 0.3 && (m.f[2].flatness - m.dry[2].flatness).abs() < 0.05 => Some("a resonator that leaves the chord's spectrum as it was".into()),
        _ => None,
    }
}

#[test]
fn every_clouds_preset_sounds_tails_off_and_differs() {
    let b = h::bank("clouds");
    let lim = Limits { peak_lo: 0.08, peak_hi: 0.95, release_ratio: 0.15, min_param: 0.03, min_audio: 0.0 };
    let rules = h::Rules { limits: lim, min_audio: 0.08, rule: &rule, no_input: &|_| false };
    let v = h::run(&b, &rules, |_, pv, input| render(pv, input));
    assert!(v.is_empty(), "{} violations:\n{}", v.len(), v.join("\n"));
}

#[test]
fn the_bank_is_big_every_label_is_real_and_loads_exactly() {
    let b = h::bank("clouds");
    assert!(b.presets.len() >= 60, "{} presets", b.presets.len());
    let app = new_app();
    let labels: Vec<String> = app.instance_params().into_iter().filter(|p| p.norm.is_some()).map(|p| p.label).collect();
    for (l, _) in &b.init {
        assert!(labels.contains(l), "init: unknown control '{l}'");
    }
    for c in &b.categories {
        assert!(b.presets.iter().filter(|p| &p.category == c).count() >= 2, "category {c} has fewer than 2 presets");
    }
    for p in &b.presets {
        assert!(p.purpose.ends_with('.') && p.purpose.chars().count() >= 24, "{}: purpose '{}'", p.name, p.purpose);
        for (l, _) in &p.values {
            assert!(labels.contains(l), "{}: unknown control '{l}'", p.name);
        }
        let mut a = new_app();
        let pv = h::full(&b, p);
        a.restore_params(&h::params_of(&pv));
        let got = a.instance_params();
        for (l, want) in &pv {
            let g = got.iter().find(|x| &x.label == l).and_then(|x| x.norm).unwrap();
            // Pitch, Mode and Firmware are stepped or snapped: allow one step
            assert!((g - want).abs() < 0.12, "{}: {l} loaded as {g}, the bank says {want}", p.name);
        }
    }
}

#[test]
fn a_preset_never_touches_the_players_routing_or_level() {
    let b = h::bank("clouds");
    for p in &b.presets {
        for (l, _) in b.init.iter().chain(p.values.iter()) {
            assert!(!l.to_lowercase().contains("input") && l != "Trigger", "{}: '{l}' belongs to the player", p.name);
        }
    }
}
