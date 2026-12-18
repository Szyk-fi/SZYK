use rove_runtime::{builtins, resources};
use rove_sdk::AudioConfig;

use rove_audio::effect_adapter::Effect;

#[test]
fn registered_effects_partition_and_reset_identically() {
    let registry = builtins::registry().expect("registry");
    for effect in Effect::ALL {
        let id = effect.id();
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
    for id in [
        "three_band_eq",
        "multiband_compressor",
        "multiband_expander",
    ] {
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

#[test]
fn color_effects_neutral_and_active() {
    let registry = builtins::registry().expect("registry");
    for id in [
        "peak_eq_bank",
        "vowel_morph",
        "adaa_hard_clip",
        "adaa_soft_clip",
        "adaa_rectifier",
        "sine_tremolo",
        "sine_ring_mod",
        "sine_auto_pan",
    ] {
        let state = registry.defaults(id).expect("state");
        let mut processor = registry.instantiate(&state).expect("processor");
        processor.prepare(rove_sdk::TARGET).expect("prepare");
        let original = [0.25; 128];
        let (mut l, mut r) = (original, original);
        processor.process(&mut l, &mut r);
        assert_eq!((l, r), (original, original), "{id} neutral");
        for control in state.descriptor().controls {
            assert!(processor.set_parameter(control.local_id, control.parameter.max));
        }
        processor.prepare(rove_sdk::TARGET).expect("prepare active");
        let mut changed = false;
        for _ in 0..32 {
            let (mut l, mut r) = (original, original);
            processor.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()));
            changed |= l.iter().chain(&r).any(|x| (*x - 0.25).abs() > 0.001);
        }
        assert!(changed, "{id} active");
    }
}

#[test]
fn delay_effects_have_neutral_defaults_and_active_impulse_response() {
    let registry = builtins::registry().expect("registry");
    for id in [
        "sndkit_chorus",
        "daisy_flanger",
        "daisy_stereo_chorus",
        "daisy_phaser",
        "clock_delay",
        "multi_tap_delay",
        "comb_filter",
        "stereo_decorrelator",
    ] {
        let state = registry.defaults(id).expect("state");
        let mut processor = registry.instantiate(&state).expect("processor");
        processor.prepare(rove_sdk::TARGET).expect("prepare");
        let (mut l, mut r) = ([0.25; 128], [-0.125; 128]);
        processor.process(&mut l, &mut r);
        assert_eq!((l, r), ([0.25; 128], [-0.125; 128]), "{id}");
        for control in state.descriptor().controls {
            assert!(processor.set_parameter(control.local_id, control.parameter.max));
        }
        processor.prepare(rove_sdk::TARGET).expect("active");
        let mut tail = false;
        for block in 0..800 {
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            if block == 0 {
                l[0] = 0.5;
                r[0] = 0.5;
            }
            processor.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()), "{id}");
            tail |= l
                .iter()
                .skip(1)
                .chain(r.iter().skip(1))
                .any(|x| x.abs() > 0.00001);
            if block > 0 {
                tail |= l[0].abs() > 0.00001 || r[0].abs() > 0.00001;
            }
        }
        assert!(tail, "{id} missing impulse tail");
    }
}

#[test]
fn space_effects_produce_prepared_wet_responses() {
    let registry = builtins::registry().expect("registry");
    for id in [
        "allpass_diffuser",
        "spring_reverb",
        "plate_reverb",
        "shimmer_reverb",
        "pitch_octave_up",
        "pitch_octave_down",
        "pitch_fifth_up",
        "short_convolution",
    ] {
        let state = registry.defaults(id).expect("state");
        let mut processor = registry.instantiate(&state).expect("processor");
        processor.prepare(rove_sdk::TARGET).expect("prepare");
        let (mut l, mut r) = ([0.25; 128], [-0.125; 128]);
        processor.process(&mut l, &mut r);
        assert_eq!((l, r), ([0.25; 128], [-0.125; 128]), "{id}");
        for control in state.descriptor().controls {
            assert!(processor.set_parameter(control.local_id, control.parameter.max));
        }
        processor.prepare(rove_sdk::TARGET).expect("active");
        let mut energy = 0.0_f64;
        for block in 0..400 {
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            if block < 4 {
                for (i, (left, right)) in l.iter_mut().zip(&mut r).enumerate() {
                    let v = if i % 13 < 6 { 0.25 } else { -0.25 };
                    *left = v;
                    *right = v;
                }
            }
            processor.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()), "{id}");
            if block >= 4 {
                energy += l
                    .iter()
                    .chain(&r)
                    .map(|x| f64::from(*x).powi(2))
                    .sum::<f64>();
            }
        }
        assert!(energy > 0.000001, "{id} missing wet energy");
    }
}

#[test]
fn spectral_cartridges_stream_and_capture_without_nonfinite_output() {
    let registry = builtins::registry().expect("registry");
    for id in [
        "spectral_gate",
        "spectral_blur",
        "magnitude_freeze",
        "phase_freeze",
        "spectral_dynamics",
        "harmonic_mask",
        "spectral_delay",
    ] {
        let state = registry.defaults(id).expect("state");
        let mut processor = registry.instantiate(&state).expect("processor");
        processor.prepare(rove_sdk::TARGET).expect("prepare");
        let original = core::array::from_fn::<_, 128, _>(|i| if i % 17 < 8 { 0.25 } else { -0.25 });
        for _ in 0..8 {
            let (mut l, mut r) = (original, original);
            processor.process(&mut l, &mut r);
            assert_eq!((l, r), (original, original), "{id} dry");
        }
        for control in state.descriptor().controls {
            let value = match control.parameter.id {
                "attenuation" => 0.0,
                "threshold" => {
                    if id == "spectral_gate" {
                        0.9
                    } else {
                        0.001
                    }
                }
                _ => control.parameter.max,
            };
            assert!(processor.set_parameter(control.local_id, value));
        }
        // A freeze holds the spectrum captured when hold engages. Feeding the
        // same stationary signal afterwards reproduces that spectrum, so the
        // output would legitimately equal the input. Switch to a different
        // signal after the capture so the test proves the hold is audible.
        let other = core::array::from_fn::<_, 128, _>(|i| if i % 5 < 2 { 0.1 } else { -0.1 });
        let freezes = matches!(id, "magnitude_freeze" | "phase_freeze");
        let mut changed = false;
        for block in 0..64 {
            let input = if freezes && block >= 8 {
                other
            } else {
                original
            };
            let (mut l, mut r) = (input, input);
            processor.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()), "{id}");
            changed |= l.iter().zip(input).any(|(x, y)| (*x - y).abs() > 0.001);
        }
        assert!(changed, "{id} active");
    }
}

#[test]
fn captured_audio_survives_freeze_and_limiter_bounds_peaks() {
    let registry = builtins::registry().expect("registry");
    for id in ["live_grain_cloud", "reverse_grain_cloud", "capture_loop"] {
        let state = registry.defaults(id).expect("state");
        let mut processor = registry.instantiate(&state).expect("processor");
        processor.prepare(rove_sdk::TARGET).expect("prepare");
        for _ in 0..300 {
            let (mut l, mut r) = ([0.5; 128], [0.5; 128]);
            processor.process(&mut l, &mut r);
            assert_eq!((l, r), ([0.5; 128], [0.5; 128]));
        }
        for control in state.descriptor().controls {
            if matches!(control.parameter.id, "mix" | "hold") {
                assert!(processor.set_parameter(control.local_id, 1.0));
            }
        }
        let mut energy = 0.0_f64;
        for block in 0..200 {
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            processor.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()));
            if block > 10 {
                energy += l
                    .iter()
                    .chain(&r)
                    .map(|x| f64::from(*x).powi(2))
                    .sum::<f64>();
            }
        }
        assert!(energy > 0.001, "{id} missing captured audio");
    }
    let state = registry.defaults("lookahead_limiter").expect("state");
    let mut limiter = registry.instantiate(&state).expect("limiter");
    assert!(limiter.set_parameter(0, 0.25));
    assert!(limiter.set_parameter(2, 1.0));
    limiter.prepare(rove_sdk::TARGET).expect("prepare");
    for _ in 0..8 {
        let (mut l, mut r) = ([2.0; 128], [-1.0; 128]);
        limiter.process(&mut l, &mut r);
        assert!(l.iter().chain(&r).all(|x| x.abs() <= 0.25));
    }
}

#[test]
fn partitioned_cartridge_renders_later_ir_partitions() {
    let registry = builtins::registry().expect("registry");
    let state = registry.defaults("partitioned_convolution").expect("state");
    let mut processor = registry.instantiate(&state).expect("processor");
    assert!(processor.set_parameter(0, 1.0));
    processor.prepare(rove_sdk::TARGET).expect("prepare");
    let mut response = [0.0; 1024];
    for (i, block) in response.chunks_mut(128).enumerate() {
        let mut right = [0.0; 128];
        if i == 0 {
            block[0] = 1.0;
        }
        processor.process(block, &mut right);
        assert!(right.iter().all(|x| x.abs() < 0.000001));
    }
    assert!((response[64] - 0.5).abs() < 0.000001);
    assert!((response[965] - 0.06).abs() < 0.000001);
}
