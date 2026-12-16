use rove_runtime::builtins;

#[test]
fn spectral_morph_routes_each_input_at_the_endpoints() {
    let registry = builtins::registry().expect("registry");
    let state = registry.defaults("spectral_morph").expect("state");
    let mut engine = registry.instantiate(&state).expect("engine");
    assert!(engine.set_parameter(1, 1.0));
    for (amount, expected) in [(0.0, 0.25), (1.0, -0.5)] {
        assert!(engine.set_parameter(0, amount));
        engine.prepare(rove_sdk::TARGET).expect("prepare");
        for block in 0..12 {
            let (mut l, mut r) = ([0.25; 128], [-0.5; 128]);
            engine.process(&mut l, &mut r);
            if block >= 4 {
                assert!(l.iter().chain(&r).all(|v| (*v - expected).abs() < 0.0001));
            }
        }
    }
}

#[test]
fn cross_and_onset_have_neutral_defaults() {
    let registry = builtins::registry().expect("registry");
    for id in ["spectral_cross_synthesis", "spectral_onset_gate"] {
        let state = registry.defaults(id).expect("state");
        let mut engine = registry.instantiate(&state).expect("engine");
        engine.prepare(rove_sdk::TARGET).expect("prepare");
        for _ in 0..8 {
            let (mut l, mut r) = ([0.25; 128], [-0.5; 128]);
            engine.process(&mut l, &mut r);
            assert_eq!((l, r), ([0.25; 128], [-0.5; 128]));
        }
    }
}
