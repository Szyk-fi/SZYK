use rove_runtime::{builtins, preset, registry::RegistryError};
use rove_sdk::{app::Update, midi::NoteEvent};

#[test]
fn registered_apps_have_valid_unique_controls_and_independent_state() {
    let registry = builtins::registry().expect("registry");
    let expected = [
        "adaa_hard_clip",
        "adaa_rectifier",
        "adaa_soft_clip",
        "adsr",
        "allpass_diffuser",
        "bead_grains",
        "bowed_string",
        "braids_fold",
        "capture_loop",
        "clips",
        "clock_delay",
        "cloud_grains",
        "collision_shaker",
        "comb_filter",
        "cv_deadband",
        "cv_dual_hold",
        "cv_portamento",
        "cv_step_quantizer",
        "cv_threshold",
        "cv_track_hold",
        "daisy_decimator",
        "daisy_dust_trigger",
        "daisy_flanger",
        "daisy_ladder",
        "daisy_overdrive",
        "daisy_phaser",
        "daisy_stereo_chorus",
        "daisy_texture",
        "daisy_wavefolder",
        "dc_reject",
        "direct_hard_clip",
        "direct_soft_clip",
        "direct_wavefold",
        "dj",
        "downward_expander",
        "dsp_hold_lab",
        "elements_body",
        "euclidean_rhythm",
        "exponential_ahr",
        "exponential_cv_map",
        "floating_wavetable",
        "fm_six",
        "foundry_lanes",
        "foundry_sources",
        "foundry_spatial",
        "frames_morph",
        "gate_edge_detector",
        "glottal_voice",
        "harmonic_bank",
        "harmonic_exciter",
        "harmonic_mask",
        "kastle_pattern",
        "kastle_rungler",
        "kastle_sequencer",
        "kastle_swing",
        "live_grain_cloud",
        "lookahead_limiter",
        "looper",
        "magnitude_freeze",
        "marbles_motion",
        "modal_instrument",
        "morph_effect",
        "morph_filter",
        "multi_tap_delay",
        "multiband_compressor",
        "multiband_expander",
        "noise_gate",
        "one_pole_highpass",
        "one_pole_lowpass",
        "oral_voice",
        "particle_cloud",
        "partitioned_convolution",
        "peak_eq_bank",
        "peaks_dual_lfo",
        "phase_freeze",
        "phase_instrument",
        "pitch_fifth_up",
        "pitch_octave_down",
        "pitch_octave_up",
        "plaits_additive",
        "plaits_bass_drum",
        "plaits_chiptune",
        "plaits_chord",
        "plaits_fm",
        "plaits_grain",
        "plaits_hi_hat",
        "plaits_modal",
        "plaits_noise",
        "plaits_particle",
        "plaits_pd",
        "plaits_six_bass",
        "plaits_six_keys",
        "plaits_six_texture",
        "plaits_snare_drum",
        "plaits_speech",
        "plaits_string",
        "plaits_string_machine",
        "plaits_swarm",
        "plaits_terrain",
        "plaits_va",
        "plaits_vcf",
        "plaits_wavetable",
        "plaits_ws",
        "plate_reverb",
        "plinky_random_arp",
        "plinky_traversal",
        "probability_gate",
        "program_stereo",
        "quad_ramp",
        "quad_slope",
        "quantized_glide",
        "random_jitter",
        "random_line",
        "reed_pipe",
        "reference_poly",
        "reverse_grain_cloud",
        "rings_body",
        "sample_grain_bank",
        "sample_loop_bank",
        "shimmer_reverb",
        "short_convolution",
        "signed_increment",
        "sine_auto_pan",
        "sine_ring_mod",
        "sine_tremolo",
        "sndkit_chorus",
        "sndkit_clock",
        "sndkit_fm_pair",
        "sndkit_formant",
        "sndkit_metro",
        "sndkit_noise_percussion",
        "sndkit_parametric_eq",
        "spectral_blur",
        "spectral_cross_synthesis",
        "spectral_delay",
        "spectral_dynamics",
        "spectral_effect",
        "spectral_gate",
        "spectral_morph",
        "spectral_onset_gate",
        "spring_reverb",
        "stages_segment",
        "stereo_crossfeed",
        "stereo_decorrelator",
        "stereo_delay",
        "stereo_reverb",
        "stereo_width",
        "streams_flux",
        "string_instrument",
        "struck_membrane",
        "struck_metal_bar",
        "svf_allpass",
        "svf_notch",
        "table_sequence",
        "texture_effect",
        "three_band_eq",
        "tides_classic",
        "timed_gate",
        "transient_shaper",
        "trigger_counter",
        "trigger_divider",
        "trigger_random",
        "trigger_switch",
        "triggered_ahr",
        "voice_patch",
        "vowel_morph",
        "warps_analog_ring",
        "warps_comparator",
        "warps_cross",
        "warps_crossfade",
        "warps_digital_ring",
        "warps_wavefold",
        "warps_xor",
        "water_drop",
        "yarns_chord",
    ];
    let mut actual: Vec<_> = registry.descriptors().map(|d| d.id).collect();
    actual.sort_unstable();
    assert_eq!(actual.as_slice(), expected.as_slice());
    for id in expected {
        assert!(registry.defaults(id).is_ok());
    }
    for descriptor in registry.descriptors() {
        descriptor.validate().expect("schema");
        let mut a = registry.defaults(descriptor.id).expect("state");
        let b = registry.defaults(descriptor.id).expect("state");
        for control in descriptor.controls {
            let p = control.parameter;
            assert_eq!(a.get(p.id), Some(p.default));
            assert!(a.set(p.id, f32::NAN).is_err());
            a.set(p.id, p.min).expect("value");
            assert_eq!(b.get(p.id), Some(p.default));
        }
        a.reset();
        assert_eq!(preset::encode(&a), preset::encode(&b));
    }
}

#[test]
fn presets_round_trip_and_reject_bad_schema_or_values() {
    let registry = builtins::registry().expect("registry");
    let mut state = registry.defaults("stereo_delay").expect("state");
    state.set("time_ms", 123.456).expect("time");
    state.set("feedback", -0.8).expect("feedback");
    let encoded = preset::encode(&state);
    let restored = preset::decode(&registry, &encoded).expect("preset");
    assert_eq!(preset::encode(&restored), encoded);
    assert_eq!(
        preset::decode(
            &registry,
            &encoded.replace("stereo_delay 1", "stereo_delay 2")
        )
        .expect_err("version"),
        preset::PresetError::Version
    );
    assert!(preset::decode(&registry, &format!("{encoded}mix=0.1\n")).is_err());
    assert!(preset::decode(&registry, "ROVE-PRESET 1\nstereo_delay 1\nmix=0.1\n").is_err());
    assert!(preset::decode(&registry, &encoded.replace("mix=0.5", "mix=NaN")).is_err());
    assert_eq!(
        state.set("unknown", 0.0),
        Err(RegistryError::UnknownControl)
    );
    assert!(preset::decode(&registry, &"x".repeat(32769)).is_err());
}

#[test]
fn registered_processors_accept_live_schema_bounds() {
    let registry = builtins::registry().expect("registry");
    for descriptor in registry.descriptors() {
        let state = registry.defaults(descriptor.id).expect("state");
        if state.signal_ports().is_some() {
            let mut processor = registry
                .instantiate_signal(&state)
                .expect("signal processor");
            processor.prepare(rove_sdk::TARGET).expect("prepare");
            for control in descriptor.controls {
                for value in [
                    control.parameter.min,
                    control.parameter.default,
                    control.parameter.max,
                ] {
                    assert!(processor.set_control(control.local_id, value));
                }
                assert!(!processor.set_control(control.local_id, f32::NAN));
            }
            continue;
        }
        let mut processor = registry.instantiate(&state).expect("processor");
        processor.prepare(rove_sdk::TARGET).expect("prepare");
        for control in descriptor.controls {
            if control.update == Update::Live {
                for value in [
                    control.parameter.min,
                    control.parameter.default,
                    control.parameter.max,
                ] {
                    assert!(processor.set_parameter(control.local_id, value));
                }
                assert!(!processor.set_parameter(control.local_id, f32::NAN));
            } else {
                assert!(!processor.set_parameter(control.local_id, control.parameter.default));
            }
        }
    }
}

#[test]
fn restored_synth_gain_is_used_after_prepare() {
    let registry = builtins::registry().expect("registry");
    let mut state = registry.defaults("reference_poly").expect("state");
    state.set("gain", 0.0).expect("gain");
    let restored = preset::decode(&registry, &preset::encode(&state)).expect("preset");
    let mut silent = registry.instantiate(&restored).expect("synth");
    let mut audible = registry
        .instantiate(&registry.defaults("reference_poly").expect("state"))
        .expect("synth");
    for synth in [&mut silent, &mut audible] {
        synth.prepare(rove_sdk::TARGET).expect("prepare");
        assert!(synth.note(NoteEvent::On {
            channel: 0,
            key: 69,
            velocity: 127
        }));
    }
    let mut l = [0.0; 128];
    let mut r = l;
    silent.process(&mut l, &mut r);
    assert_eq!(l, [0.0; 128]);
    audible.process(&mut l, &mut r);
    assert!(l.iter().any(|v| v.abs() > 0.001));
}
