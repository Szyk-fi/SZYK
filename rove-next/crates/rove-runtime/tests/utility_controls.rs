use rove_runtime::builtins;
use rove_sdk::signal::SignalProcessor;

fn processor(id: &str) -> Box<dyn SignalProcessor> {
    let registry = builtins::registry().expect("registry");
    let state = registry.defaults(id).expect("state");
    let mut processor = registry.instantiate_signal(&state).expect("processor");
    processor.prepare(rove_sdk::TARGET).expect("prepare");
    processor
}

#[test]
fn quantizer_endpoints_and_deadband_memory() {
    let mut quantizer = processor("cv_step_quantizer");
    let mut out = [0.0];
    quantizer.tick(&[-1.0, 0.0], &mut out);
    assert_eq!(out, [-1.0]);
    quantizer.tick(&[1.0, 0.0], &mut out);
    assert_eq!(out, [1.0]);
    assert!(quantizer.set_control(0, 3.0));
    quantizer.tick(&[0.0, 0.0], &mut out);
    assert_eq!(out, [0.0]);
    let mut deadband = processor("cv_deadband");
    deadband.tick(&[0.5, 0.0], &mut out);
    assert!((out[0] - 0.45).abs() < 1e-6);
    deadband.tick(&[0.47, 0.0], &mut out);
    assert!((out[0] - 0.45).abs() < 1e-6);
    assert!(deadband.set_control(0, 0.0));
    deadband.tick(&[0.47, 0.0], &mut out);
    assert_eq!(out, [0.47]);
}

#[test]
fn dual_hold_and_edge_ports_have_distinct_values() {
    let mut hold = processor("cv_dual_hold");
    let mut out = [0.0; 2];
    hold.tick(&[0.25, 1.0, 0.0], &mut out);
    assert_eq!(out, [0.25, 0.25]);
    hold.tick(&[0.75, 1.0, 0.0], &mut out);
    assert_eq!(out, [0.25, 0.75]);
    hold.tick(&[-0.5, 0.0, 0.0], &mut out);
    assert_eq!(out, [0.25, 0.75]);
    hold.tick(&[-0.5, 1.0, 0.0], &mut out);
    assert_eq!(out, [-0.5, -0.5]);
    let mut edges = processor("gate_edge_detector");
    let mut out = [0.0; 3];
    for (input, expected) in [
        (0.0, [0.0, 0.0, 0.0]),
        (1.0, [1.0, 0.0, 1.0]),
        (1.0, [0.0, 0.0, 1.0]),
        (0.0, [0.0, 1.0, 0.0]),
    ] {
        edges.tick(&[input, 0.0], &mut out);
        assert_eq!(out, expected);
    }
}

#[test]
fn dust_repeats_seed_and_preserves_low_samples_between_pulses() {
    let mut a = processor("daisy_dust_trigger");
    let mut b = processor("daisy_dust_trigger");
    assert!(a.set_control(0, 100.0));
    assert!(b.set_control(0, 100.0));
    let mut previous = false;
    let mut count = 0;
    for _ in 0..48000 {
        let (mut x, mut y) = ([0.0; 2], [0.0; 2]);
        a.tick(&[0.0], &mut x);
        b.tick(&[0.0], &mut y);
        assert_eq!(x, y);
        if x[0] == 1.0 {
            assert!(!previous);
            assert!((0.0..=1.0).contains(&x[1]));
            count += 1;
        } else {
            assert_eq!(x, [0.0, 0.0]);
        }
        previous = x[0] == 1.0;
    }
    assert!((50..=150).contains(&count), "{count} pulses");
}
