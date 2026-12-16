use rove_runtime::{builtins, resources};
use rove_sdk::AudioConfig;

const IDS: [&str; 10] = [
    "stereo_width",
    "stereo_crossfeed",
    "transient_shaper",
    "harmonic_exciter",
    "morph_filter",
    "noise_gate",
    "downward_expander",
    "three_band_eq",
    "multiband_compressor",
    "multiband_expander",
];

#[test]
fn registered_effects_partition_and_reset_identically() {
    let registry = builtins::registry().expect("registry");
    for id in IDS {
        let state = registry.defaults(id).expect("state");
        assert!(resources::native_buffer_bytes(&state) > 0);
        let mut a = registry.instantiate(&state).expect("first instance");
        let mut b = registry.instantiate(&state).expect("second instance");
        for rate in [8000, 48000, 192000] {
            let config = AudioConfig {
                sample_rate: rate,
                max_frames: 128,
            };
            a.prepare(config).expect("prepare");
            b.prepare(config).expect("prepare");
            for control in state.descriptor().controls {
                let key = control.local_id;
                assert!(a.supports_modulation(key));
                assert!(b.supports_modulation(key));
                assert!(a.set_parameter(key, control.parameter.max));
                assert!(b.set_parameter(key, control.parameter.max));
                assert!(a.set_modulation(key, -0.25));
                assert!(b.set_modulation(key, -0.25));
                assert!(!a.set_parameter(key, f32::NAN));
                assert!(!a.set_modulation(key, f32::INFINITY));
            }
            assert!(!a.set_parameter(u32::MAX, 0.0));
            assert!(!a.set_modulation(u32::MAX, 0.0));
            let original_l = core::array::from_fn::<_, 128, _>(|i| (i % 17) as f32 / 17.0);
            let original_r = core::array::from_fn::<_, 128, _>(|i| -((i % 11) as f32) / 11.0);
            let (mut al, mut ar) = (original_l, original_r);
            let (mut bl, mut br) = (original_l, original_r);
            a.process(&mut al, &mut ar);
            for (l, r) in bl.chunks_mut(7).zip(br.chunks_mut(7)) {
                b.process(l, r);
            }
            assert_eq!(al, bl, "{id} left at {rate}");
            assert_eq!(ar, br, "{id} right at {rate}");
            assert!(al.iter().chain(&ar).all(|x| x.is_finite()));

            a.prepare(config).expect("reset");
            b.prepare(config).expect("reset");
            let (mut al, mut ar) = (original_l, original_r);
            let (mut bl, mut br) = (original_l, original_r);
            a.process(&mut al, &mut ar);
            b.process(&mut bl, &mut br);
            assert_eq!((al, ar), (bl, br));
        }
    }
}

#[test]
fn width_modulation_is_separate_from_saved_base_and_instance_state() {
    let registry = builtins::registry().expect("registry");
    let state = registry.defaults("stereo_width").expect("state");
    let mut a = registry.instantiate(&state).expect("first");
    let mut b = registry.instantiate(&state).expect("second");
    a.prepare(rove_sdk::TARGET).expect("prepare");
    b.prepare(rove_sdk::TARGET).expect("prepare");
    assert!(a.set_modulation(0, -0.5));
    let (mut l, mut r) = ([0.75], [-0.25]);
    a.process(&mut l, &mut r);
    assert_eq!((l, r), ([0.25], [0.25]));
    let (mut l, mut r) = ([0.75], [-0.25]);
    b.process(&mut l, &mut r);
    assert_eq!((l, r), ([0.75], [-0.25]));
    assert!(a.set_modulation(0, 0.0));
    a.process(&mut l, &mut r);
    assert_eq!((l, r), ([0.75], [-0.25]));
    assert_eq!(state.get("width"), Some(1.0));
}

#[test]
fn gate_and_expander_reduce_quiet_signals_without_cross_channel_leakage() {
    let registry = builtins::registry().expect("registry");
    for id in ["noise_gate", "downward_expander"] {
        let state = registry.defaults(id).expect("state");
        let mut processor = registry.instantiate(&state).expect("processor");
        for control in state.descriptor().controls {
            let value = match control.parameter.id {
                "threshold" => 0.5,
                "floor" | "hold_ms" => 0.0,
                "strength" => 1.0,
                _ => continue,
            };
            assert!(processor.set_parameter(control.local_id, value));
        }
        processor.prepare(rove_sdk::TARGET).expect("prepare");
        for _ in 0..400 {
            let (mut l, mut r) = ([0.1; 64], [0.0; 64]);
            processor.process(&mut l, &mut r);
            assert!(l.iter().all(|x| x.is_finite()));
            assert_eq!(r, [0.0; 64]);
        }
        let (mut l, mut r) = ([0.1], [0.0]);
        processor.process(&mut l, &mut r);
        assert!(l[0] < 0.03, "{id}");
        assert_eq!(r, [0.0]);
    }
}

#[test]
fn multiband_neutral_defaults_reconstruct_normalized_stereo() {
    let registry = builtins::registry().expect("registry");
    for id in ["three_band_eq", "multiband_compressor", "multiband_expander"] {
        let state = registry.defaults(id).expect("state");
        let mut processor = registry.instantiate(&state).expect("processor");
        processor.prepare(rove_sdk::TARGET).expect("prepare");
        for i in 0..1024 {
            let input = [(i % 23) as f32 / 23.0 - 0.5, (i % 31) as f32 / 31.0 - 0.5];
            let (mut l, mut r) = ([input[0]], [input[1]]);
            processor.process(&mut l, &mut r);
            assert!((l[0] - input[0]).abs() < 1e-6);
            assert!((r[0] - input[1]).abs() < 1e-6);
        }
    }
}
