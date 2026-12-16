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
            let config = AudioConfig { sample_rate: rate, max_frames: 128 };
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
                let inputs = [clock, reset];
                let input = if kind.inputs().len() == 1 { &inputs[1..] } else { &inputs[..] };
                let (mut x, mut y) = ([0.0], [0.0]);
                a.tick(input, &mut x);
                b.tick(input, &mut y);
                assert_eq!(x, y, "{}", kind.id());
                assert!(kind.outputs()[0].kind.accepts(x[0]));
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
