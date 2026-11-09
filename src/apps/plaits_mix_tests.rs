//! Plaits: what one key sounds like, and the Output MIX / SOLO option.
//!
//! The investigation behind it (measured, `one_key_is_one_voice_for_every_preset`): a pad press gates exactly one voice
//! slot, the mono and poly paths render the same waveform, there is no chord / arp / firmware-fade voice behind a
//! preset. What stacks is *overlap*: Poly is the default voice mode and no preset sets it, so every key owns a voice and
//! the previous key's release tail (ADSR release plus the low-pass gate's decay, slots keep their pitch until stolen)
//! keeps sounding under the next one. MIX keeps that (the sound people like); SOLO lets only the newest key's voice speak.
use super::*;
use crate::audio::AudioProcessor;
use crate::presets::bank::Bank;
use crate::presets::generic::Generic;
use crate::presets::store::Store;

const SR: f32 = 48_000.0;
const BLOCK: usize = 512;

fn bank() -> Bank {
    Bank::parse(&std::fs::read_to_string(crate::presets::export::bank_path("plaits")).unwrap()).unwrap()
}
fn fresh() -> PlaitsApp {
    PlaitsApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(1.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
}
fn with_preset(i: usize) -> PlaitsApp {
    let b = bank();
    let mut app = fresh();
    let dir = std::env::temp_dir().join(format!("pl2-mix-{}-{i}", std::process::id()));
    let store = Store::new(dir.clone());
    let mut g = Generic::new(b, &store, &mut app);
    assert!(g.load(&mut app, i));
    let _ = std::fs::remove_dir_all(dir);
    app
}
fn pads(on: &[usize]) -> Input {
    let mut i = Input::default();
    for &p in on {
        i.grid[p] = true;
        i.pad_pressure[p] = crate::app::SIM_PAD_PRESSURE;
    }
    i
}
fn blocks(app: &mut PlaitsApp, proc: &mut dyn AudioProcessor, held: &[usize], n: usize, out: &mut Vec<f32>) {
    app.tick(&pads(held));
    let mut b = [0.0f32; BLOCK];
    for _ in 0..n {
        proc.process(&mut b, 1, SR);
        out.extend_from_slice(&b);
    }
}
/// Key 12 held, then key 14 (legato: 12 released as 14 goes down), then everything released and left to ring.
fn legato_run(app: &mut PlaitsApp, solo: Option<bool>) -> (Vec<f32>, usize, usize) {
    if let Some(s) = solo {
        app.params.out_solo.store(s, Ordering::Relaxed);
    }
    let mut proc = app.audio_processor().unwrap();
    let mut out = Vec::new();
    blocks(app, proc.as_mut(), &[12], 30, &mut out);
    let second = out.len();
    blocks(app, proc.as_mut(), &[14], 30, &mut out);
    let release = out.len();
    blocks(app, proc.as_mut(), &[], 60, &mut out);
    (out, second, release)
}
fn fnv(v: &[f32]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for x in v {
        for b in x.to_bits().to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}
/// The goertzel power of `hz` over `x`.
fn power_at(x: &[f32], hz: f32) -> f32 {
    let w = 2.0 * std::f32::consts::PI * hz / SR;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (n, s) in x.iter().enumerate() {
        re += *s as f64 * (w as f64 * n as f64).cos();
        im += *s as f64 * (w as f64 * n as f64).sin();
    }
    ((re * re + im * im) / (x.len() as f64).powi(2)) as f32
}

#[test]
fn one_key_is_one_voice_for_every_preset() {
    let n = bank().presets.len();
    assert_eq!(n, 112);
    for i in 0..n {
        let mut app = with_preset(i);
        assert!(!app.params.chord_mode.load(Ordering::Relaxed), "preset {i}: no chord voices");
        assert_eq!(app.params.firmware.load(Ordering::Relaxed), 0, "preset {i}: stock firmware, so no cross-fade voice");
        let mut proc = app.audio_processor().unwrap();
        let mut out = Vec::new();
        blocks(&mut app, proc.as_mut(), &[12], 4, &mut out);
        let gates = app.params.slots.lock().unwrap().iter().filter(|s| s.2).count();
        assert_eq!(gates, 1, "preset {i}: a pad press gates one voice slot");
        assert!(!app.params.out_solo.load(Ordering::Relaxed), "preset {i}: MIX is the default");
    }
}

#[test]
fn output_defaults_to_mix_is_a_control_a_setting_and_a_saved_parameter() {
    let mut a = fresh();
    assert_eq!(a.leaf_value(Selection::OutputMode), "Mix");
    assert_eq!(a.leaf_name(Selection::OutputMode), "Output");
    a.edit(Selection::OutputMode, 1);
    assert_eq!(a.leaf_value(Selection::OutputMode), "Solo");
    assert!(a.instrument_settings().iter().any(|s| s.label == "Output" && s.value == "Solo"), "reachable from the settings list / encoder");
    let saved = a.instance_params();
    assert!(saved.iter().any(|p| p.label == "Output" && p.norm == Some(1.0)), "persisted with the app state");
    let mut b = fresh();
    b.restore_params(&saved);
    assert_eq!(b.leaf_value(Selection::OutputMode), "Solo", "and restored");
    b.reset(Selection::OutputMode);
    assert_eq!(b.leaf_value(Selection::OutputMode), "Mix");
    // The menu row exists in the Voice group.
    assert!(group_leaves(2).iter().any(|s| *s == Selection::OutputMode));
}

#[test]
fn a_preset_can_carry_solo_and_loading_another_returns_to_mix() {
    let b = bank();
    let mut app = fresh();
    let dir = std::env::temp_dir().join(format!("pl2-mix-carry-{}", std::process::id()));
    let store = Store::new(dir.clone());
    let mut g = Generic::new(b.clone(), &store, &mut app);
    app.params.out_solo.store(true, Ordering::Relaxed);
    assert!(g.load(&mut app, 0));
    assert!(!app.params.out_solo.load(Ordering::Relaxed), "a factory preset that says nothing about Output is MIX");
    // A saved user sound keeps whatever Output was on the panel.
    app.params.out_solo.store(true, Ordering::Relaxed);
    let saved = app.instance_params();
    let mut other = fresh();
    other.restore_params(&saved);
    assert!(other.params.out_solo.load(Ordering::Relaxed));
    let _ = std::fs::remove_dir_all(dir);
}

/// MIX must be exactly what the app played before the option existed. The hashes were taken from the build before the
/// change (same scenario, same presets); noise-driven engines are left out because their random generator is global.
#[test]
fn mix_is_bit_identical_to_the_output_before_the_option_existed() {
    let golden: [(usize, u64); 6] = GOLDEN;
    for (preset, want) in golden {
        let mut app = with_preset(preset);
        let (out, _, _) = legato_run(&mut app, None);
        assert_eq!(fnv(&out), want, "preset {preset} in MIX");
        let mut app = with_preset(preset);
        let (out, _, _) = legato_run(&mut app, Some(false));
        assert_eq!(fnv(&out), want, "preset {preset} with MIX set explicitly");
    }
}

const GOLDEN: [(usize, u64); 6] = [
    (0, 0x26c5f4a03a6c1a1),
    (20, 0x7e65d74b9cb5a000),
    (36, 0xcd80de7fc88ee68d),
    (40, 0x8997d863aa40d41e),
    (58, 0xa81fb090f1fb9f96),
    (98, 0x5690bb787744f0aa),
];

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
/// Key 12 down for 30 blocks, then key 14 down as 12 comes up, for 40 blocks. `alone`: key 12 never played.
fn handover(preset: usize, solo: bool, alone: bool) -> Vec<f32> {
    let mut app = with_preset(preset);
    app.params.out_solo.store(solo, Ordering::Relaxed);
    let mut proc = app.audio_processor().unwrap();
    let mut out = Vec::new();
    blocks(&mut app, proc.as_mut(), if alone { &[] } else { &[12] }, 30, &mut out);
    let at = out.len();
    blocks(&mut app, proc.as_mut(), &[14], 40, &mut out);
    out.split_off(at + 3 * BLOCK) // skip the first blocks: the old voice is being slewed out, the new one starting
}

/// The extra component, measured: what MIX plays beyond the new key's own voice is the old key's tail; SOLO plays none of it.
#[test]
fn solo_has_no_second_voice_and_mix_keeps_the_tail() {
    let mut mix_extra_seen = 0;
    for preset in [0usize, 20, 28, 40, 58] {
        let only_b = handover(preset, false, true);
        let mix = handover(preset, false, false);
        let solo = handover(preset, true, false);
        let sig = rms(&only_b);
        assert!(sig > 0.005, "preset {preset}: the new key sounds ({sig})");
        let diff = |a: &[f32]| -> f32 { rms(&a.iter().zip(&only_b).map(|(x, y)| x - y).collect::<Vec<_>>()) / sig };
        let (mix_extra, solo_extra) = (diff(&mix), diff(&solo));
        println!("preset {preset}: extra component / signal  MIX {mix_extra:.4}  SOLO {solo_extra:.6}");
        assert!(solo_extra < 1e-3, "preset {preset}: SOLO is the new key's voice and nothing else ({solo_extra})");
        assert!(solo.iter().all(|v| v.is_finite()));
        assert_ne!(fnv(&mix), fnv(&solo), "preset {preset}: SOLO differs from MIX");
        if mix_extra > 0.02 {
            mix_extra_seen += 1;
        }
    }
    assert!(mix_extra_seen >= 3, "MIX layers the old tail under the new key on most presets ({mix_extra_seen} of 5)");
}

/// With one key at a time there is nothing to remove: SOLO is MIX, sample for sample.
#[test]
fn solo_equals_mix_when_only_one_voice_ever_sounds() {
    for preset in [0usize, 40, 58] {
        let one = |solo: bool| {
            let mut app = with_preset(preset);
            app.params.out_solo.store(solo, Ordering::Relaxed);
            let mut proc = app.audio_processor().unwrap();
            let mut out = Vec::new();
            blocks(&mut app, proc.as_mut(), &[12], 30, &mut out);
            blocks(&mut app, proc.as_mut(), &[], 80, &mut out);
            out
        };
        assert_eq!(fnv(&one(false)), fnv(&one(true)), "preset {preset}: a single note, MIX == SOLO");
    }
}

/// SOLO still lets the newest key's own tail ring out after release, and switching back to MIX is click-free and exact.
#[test]
fn solo_keeps_the_last_notes_release_and_returns_to_mix() {
    let mut app = with_preset(20);
    app.params.out_solo.store(true, Ordering::Relaxed);
    let mut proc = app.audio_processor().unwrap();
    let mut out = Vec::new();
    blocks(&mut app, proc.as_mut(), &[12], 30, &mut out);
    let rel = out.len();
    blocks(&mut app, proc.as_mut(), &[], 3, &mut out);
    assert!(rms(&out[rel..]) > 0.002, "the released note still rings in SOLO");
    // Back to MIX with a second key: the signal never jumps (largest sample-to-sample step stays musical).
    app.params.out_solo.store(false, Ordering::Relaxed);
    let from = out.len();
    blocks(&mut app, proc.as_mut(), &[14], 20, &mut out);
    let worst = out[from - 1..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.5, "no click on the way back ({worst})");
}

#[test]
#[ignore]
fn print_golden() {
    for preset in [0usize, 20, 36, 40, 58, 98] {
        let h = [(); 2].map(|_| {
            let mut app = with_preset(preset);
            let (out, _, _) = legato_run(&mut app, None);
            fnv(&out)
        });
        println!("GOLDEN {preset} {:#x} {:#x} stable={}", h[0], h[1], h[0] == h[1]);
    }
}
