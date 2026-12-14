#[path = "support/legacy_envelope.rs"]
mod legacy;

use rove_audio::legacy_adsr::LegacyAdsr;
use rove_dsp::exponential_envelope::Stage;
use rove_sdk::{signal::SignalProcessor, AudioConfig};

fn compare(rate: u32, dynamic: bool) {
    let mut adapter = LegacyAdsr::default();
    adapter
        .prepare(AudioConfig {
            sample_rate: rate,
            max_frames: 128,
        })
        .expect("prepare");
    let mut reference = legacy::Envelope::new();
    let mut gate_before = false;
    let mut trigger_before = false;
    let defaults = [0.125, 0.25, 0.625, 0.125];
    for (i, &value) in defaults.iter().enumerate() {
        assert!(adapter.set_control(i as u32, value));
    }
    let mut worst = 0.0_f32;
    for frame in 0..rate * 2 {
        let gate = frame < rate / 3 || (rate / 2..rate * 3 / 4).contains(&frame);
        let manual = (rate / 2..rate * 3 / 4).contains(&frame);
        let patched_gate = gate && !manual;
        let trigger = frame == rate / 6 || frame == rate;
        let mods = if dynamic {
            let phase = (frame % 4096) as f32 / 4096.0;
            [phase * 0.13, phase * 0.11, -phase * 0.4, phase * 0.17]
        } else {
            [0.0; 4]
        };
        let [a, d, s, r] = core::array::from_fn(|i| (defaults[i] + mods[i]).clamp(0.0, 1.0));
        let edge = trigger && !trigger_before;
        if gate && (!gate_before || edge) {
            reference.fire(false);
        } else if !gate && gate_before {
            reference.release();
        } else if !gate && edge {
            reference.fire(true);
        }
        let expected = reference.step(
            legacy::seconds(a, legacy::ATTACK_RANGE),
            legacy::seconds(d, legacy::DECAY_RANGE),
            s,
            legacy::seconds(r, legacy::RELEASE_RANGE),
            rate as f32,
        );
        let mut output = [0.0];
        let [a, d, s, r] = mods;
        adapter.set_manual_gate(manual);
        adapter.tick(
            &[
                f32::from(u8::from(patched_gate)),
                f32::from(u8::from(trigger)),
                a,
                d,
                s,
                r,
            ],
            &mut output,
        );
        let actual = output[0];
        assert!((0.0..=1.0).contains(&actual));
        worst = worst.max((actual - expected).abs());
        gate_before = gate;
        trigger_before = trigger;
    }
    let tolerance = if dynamic { 0.002 } else { 1e-6 };
    assert!(
        worst <= tolerance,
        "{rate} Hz, dynamic={dynamic}, max error={worst}"
    );
}

#[test]
fn legacy_fixed_dial_traces_match_original_exponential_recurrence() {
    for rate in [44100, 48000, 96000] {
        compare(rate, false);
    }
}

#[test]
fn audio_rate_modulated_envelope_matches_original_formula_within_tolerance() {
    for rate in [44100, 48000, 96000] {
        compare(rate, true);
    }
}

#[test]
fn legacy_defaults_trigger_and_invalid_values() {
    let mut adapter = LegacyAdsr::default();
    adapter.prepare(rove_sdk::TARGET).expect("prepare");
    assert!(!adapter.set_control(4, 0.5));
    assert!(!adapter.set_control(0, f32::NAN));
    assert!(!adapter.set_control(0, 1.1));
    for id in 0..4 {
        assert!(adapter.set_control(id, 0.0));
    }
    let mut output = [0.0];
    adapter.tick(&[0.0, 1.0, 0.0, 0.0, 0.5, 0.0], &mut output);
    assert_eq!(adapter.stage(), Stage::Attack);
    assert!(adapter.level() > 0.0);
    for _ in 0..48000 {
        adapter.tick(&[0.0, 0.0, 0.0, 0.0, 0.5, 0.0], &mut output);
    }
    assert_eq!(adapter.stage(), Stage::Idle);
    assert_eq!(output, [0.0]);
    adapter.tick(&[1.0], &mut output);
    assert_eq!(output, [0.0]);
}
