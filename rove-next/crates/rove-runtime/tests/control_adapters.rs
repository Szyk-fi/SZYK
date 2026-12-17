use rove_audio::control_adapter::ControlKind;
use rove_runtime::{builtins, resources};
use rove_sdk::AudioConfig;

#[test]
fn all_control_cartridges_prepare_reset_and_emit_typed_values() {
    let registry = builtins::registry().expect("registry");
    for &kind in ControlKind::ALL {
        let state = registry.defaults(kind.id()).expect("state");
        assert!(resources::native_buffer_bytes(&state) > 0);
        let mut a = registry.instantiate_signal(&state).expect("a");
        let mut b = registry.instantiate_signal(&state).expect("b");
        assert_eq!(a.inputs(), kind.inputs());
        assert_eq!(a.outputs(), kind.outputs());
        for rate in [8000, 48000, 192000] {
            let config = AudioConfig {
                sample_rate: rate,
                max_frames: 128,
            };
            a.prepare(config).expect("prepare");
            b.prepare(config).expect("prepare");
            for control in state.descriptor().controls {
                assert!(a.set_control(control.local_id, control.parameter.max));
                assert!(b.set_control(control.local_id, control.parameter.max));
                assert!(!a.set_control(control.local_id, f32::NAN));
            }
            for n in 0..2048 {
                let clock = if n % 23 < 3 { 1.0 } else { 0.0 };
                let reset = if n == 1024 { 1.0 } else { 0.0 };
                let inputs: Vec<_> = kind
                    .inputs()
                    .iter()
                    .map(|port| match port.id {
                        "reset" => reset,
                        "clock" | "up" => clock,
                        "down" => {
                            if n % 31 == 0 {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        "phase" => (n % 64) as f32 / 64.0,
                        _ => (n % 17) as f32 / 8.0 - 1.0,
                    })
                    .collect();
                let mut x = vec![0.0; kind.outputs().len()];
                let mut y = x.clone();
                a.tick(&inputs, &mut x);
                b.tick(&inputs, &mut y);
                assert_eq!(x, y, "{}", kind.id());
                assert!(kind
                    .outputs()
                    .iter()
                    .zip(x)
                    .all(|(port, value)| port.kind.accepts(value)));
            }
        }
    }
}

#[test]
fn divider_counts_rising_edges_and_euclid_emits_exact_hits() {
    let registry = builtins::registry().expect("registry");
    for (id, expected) in [("trigger_divider", 4), ("euclidean_rhythm", 5)] {
        let state = registry.defaults(id).expect("state");
        let mut engine = registry.instantiate_signal(&state).expect("processor");
        engine.prepare(rove_sdk::TARGET).expect("prepare");
        let mut count = 0;
        for _ in 0..16 {
            for clock in [1.0, 1.0, 0.0] {
                let mut out = [0.0];
                engine.tick(&[clock, 0.0], &mut out);
                count += out[0] as u32;
            }
        }
        assert_eq!(count, expected, "{id}");
    }
}

#[test]
fn random_slot_bag_and_signed_increment() {
    let registry = builtins::registry().expect("registry");
    let state = registry.defaults("plinky_random_arp").expect("state");
    let mut arp = registry.instantiate_signal(&state).expect("arp");
    arp.prepare(rove_sdk::TARGET).expect("prepare");
    let mut used = 0_u8;
    for _ in 0..8 {
        let mut out = [0.0; 2];
        arp.tick(&[1.0, 0.0], &mut out);
        assert_eq!(out[1], 1.0);
        let bit = 1_u8 << (out[0] * 7.0).round() as u32;
        assert_eq!(used & bit, 0);
        used |= bit;
        arp.tick(&[0.0, 0.0], &mut out);
        assert_eq!(out[1], 0.0);
    }
    assert_eq!(used, 255);
    let state = registry.defaults("signed_increment").expect("state");
    let mut inc = registry.instantiate_signal(&state).expect("increment");
    inc.prepare(rove_sdk::TARGET).expect("prepare");
    let mut out = [0.0];
    inc.tick(&[1.0, 0.0, 0.0], &mut out);
    assert_eq!(out[0], 0.125);
    inc.tick(&[1.0, 0.0, 0.0], &mut out);
    assert_eq!(out[0], 0.125);
    inc.tick(&[0.0, 1.0, 0.0], &mut out);
    assert_eq!(out[0], 0.0);
}
