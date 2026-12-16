use rove_runtime::builtins;

#[test]
fn character_processors_are_transparent_at_default_and_finite_when_engaged() {
    let registry = builtins::registry().expect("registry");
    for id in [
        "daisy_decimator",
        "daisy_wavefolder",
        "daisy_overdrive",
        "warps_wavefold",
        "warps_analog_ring",
        "warps_digital_ring",
        "warps_xor",
        "warps_comparator",
        "warps_crossfade",
    ] {
        let state = registry.defaults(id).expect("state");
        let mut engine = registry.instantiate(&state).expect("engine");
        engine.prepare(rove_sdk::TARGET).expect("prepare");
        let (mut l, mut r) = ([1.25; 128], [-0.75; 128]);
        engine.process(&mut l, &mut r);
        assert_eq!((l, r), ([1.25; 128], [-0.75; 128]), "{id}");
        for control in state.descriptor().controls {
            assert!(engine.set_parameter(control.local_id, control.parameter.max));
        }
        engine.prepare(rove_sdk::TARGET).expect("active");
        let mut changed = false;
        for _ in 0..16 {
            let (mut l, mut r) = ([0.25; 128], [-0.5; 128]);
            engine.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()), "{id}");
            changed |= l.iter().any(|x| (*x - 0.25).abs() > 0.001)
                || r.iter().any(|x| (*x + 0.5).abs() > 0.001);
        }
        assert!(changed, "{id}");
    }
}
