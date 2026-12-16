use rove_runtime::builtins;

#[test]
fn exponential_map_is_monotonic_bipolar_and_neutral_at_zero() {
    let registry = builtins::registry().expect("registry");
    let state = registry.defaults("exponential_cv_map").expect("state");
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    engine.prepare(rove_sdk::TARGET).expect("prepare");
    for curve in [-1.0, 0.0, 1.0] {
        assert!(engine.set_control(0, curve));
        let mut previous = -1.0;
        for i in -100_i32..=100 {
            let input = i as f32 / 100.0;
            let mut out = [0.0];
            engine.tick(&[input, 0.0], &mut out);
            assert!(out[0] + 0.000001 >= previous);
            if curve == 0.0 || i.abs() == 100 || i == 0 {
                assert!((out[0] - input).abs() < 0.000001);
            }
            previous = out[0];
        }
    }
}
