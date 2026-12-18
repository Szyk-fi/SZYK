use rove_runtime::builtins;
use rove_sdk::AudioConfig;

#[test]
fn track_hold_follows_open_gate_then_retains_last_value() {
    let registry = builtins::registry().expect("registry");
    let state = registry.defaults("cv_track_hold").expect("state");
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    engine.prepare(rove_sdk::TARGET).expect("prepare");
    let mut out = [0.0];
    for (input, gate, expected) in [(0.25, 1.0, 0.25), (-0.5, 1.0, -0.5), (0.8, 0.0, -0.5)] {
        engine.tick(&[input, gate, 0.0], &mut out);
        assert_eq!(out[0], expected);
    }
    engine.tick(&[0.8, 0.0, 1.0], &mut out);
    assert_eq!(out[0], 0.0);
}

#[test]
fn portamento_reaches_half_amplitude_at_requested_half_time() {
    let registry = builtins::registry().expect("registry");
    let state = registry.defaults("cv_portamento").expect("state");
    let mut engine = registry.instantiate_signal(&state).expect("engine");
    for rate in [8000, 48000, 192000] {
        engine
            .prepare(AudioConfig {
                sample_rate: rate,
                max_frames: 128,
            })
            .expect("prepare");
        assert!(engine.set_control(0, 50.0));
        let mut out = [0.0];
        for _ in 0..rate / 20 {
            engine.tick(&[1.0, 0.0], &mut out);
        }
        assert!((out[0] - 0.5).abs() < 0.002, "rate {rate}: {}", out[0]);
        assert!(engine.set_control(0, 0.0));
        engine.tick(&[-0.5, 0.0], &mut out);
        assert_eq!(out[0], -0.5);
    }
}
