use rove_runtime::builtins;
use rove_sdk::Processor;

const IDS: [&str; 10] = [
    "one_pole_lowpass",
    "one_pole_highpass",
    "svf_notch",
    "svf_allpass",
    "sndkit_parametric_eq",
    "sndkit_formant",
    "dc_reject",
    "direct_hard_clip",
    "direct_soft_clip",
    "direct_wavefold",
];

fn processor(id: &str, settings: &[(&str, f32)]) -> Box<dyn Processor> {
    let registry = builtins::registry().expect("registry");
    let mut state = registry.defaults(id).expect("state");
    for (name, value) in settings {
        state.set(name, *value).expect("valid parameter");
    }
    let mut processor = registry.instantiate(&state).expect("processor");
    processor.prepare(rove_sdk::TARGET).expect("prepare");
    processor
}

#[test]
fn exact_bypass_for_finite_above_unity_input() {
    for id in IDS {
        let mut processor = processor(id, &[]);
        let (mut l, mut r) = ([1.25; 128], [-0.75; 128]);
        processor.process(&mut l, &mut r);
        assert_eq!((l, r), ([1.25; 128], [-0.75; 128]), "{id}");
    }
}

fn tone_energy(id: &str, frequency: f32, settings: &[(&str, f32)]) -> f64 {
    let mut processor = processor(id, settings);
    let mut energy = 0.0_f64;
    for block in 0..192 {
        let mut l = core::array::from_fn::<_, 128, _>(|i| {
            let phase = (block * 128 + i) as f32 * frequency / 48000.0;
            0.125 * (core::f32::consts::TAU * phase).sin()
        });
        let mut r = [0.0; 128];
        processor.process(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()), "{id}");
        assert_eq!(r, [0.0; 128], "{id} stereo isolation");
        if block >= 96 {
            energy += l.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
        }
    }
    energy
}

#[test]
fn frequency_selectivity_and_allpass_magnitude() {
    let wet = [("mix", 1.0)];
    assert!(
        tone_energy("one_pole_lowpass", 100.0, &wet)
            > 20.0 * tone_energy("one_pole_lowpass", 8000.0, &wet)
    );
    assert!(
        tone_energy("one_pole_highpass", 8000.0, &wet)
            > 20.0 * tone_energy("one_pole_highpass", 100.0, &wet)
    );
    let source = tone_energy("svf_notch", 1000.0, &[]);
    assert!(tone_energy("svf_notch", 1000.0, &wet) < 0.01 * source);
    let allpass = tone_energy("svf_allpass", 1000.0, &wet);
    assert!((allpass / source - 1.0).abs() < 0.02);
    let peak = tone_energy(
        "sndkit_parametric_eq",
        1000.0,
        &[("mix", 1.0), ("gain", 2.0)],
    );
    assert!((peak / source - 4.0).abs() < 0.1);
    assert!(
        tone_energy("sndkit_formant", 1000.0, &wet)
            > 20.0 * tone_energy("sndkit_formant", 8000.0, &wet)
    );
}

#[test]
fn dc_rejection_and_direct_transfer_curves() {
    let mut dc = processor("dc_reject", &[("mix", 1.0)]);
    for _ in 0..128 {
        let (mut l, mut r) = ([0.5; 128], [-0.5; 128]);
        dc.process(&mut l, &mut r);
    }
    let (mut l, mut r) = ([0.5; 128], [-0.5; 128]);
    dc.process(&mut l, &mut r);
    assert!(l.iter().chain(&r).all(|v| v.abs() < 0.0001));
    for (id, expected) in [
        ("direct_hard_clip", 1.0),
        ("direct_soft_clip", 1.0),
        ("direct_wavefold", 0.5),
    ] {
        let mut processor = processor(id, &[("mix", 1.0)]);
        let (mut l, mut r) = ([0.75], [-0.75]);
        processor.process(&mut l, &mut r);
        assert!((l[0] - expected).abs() < 0.0001, "{id}");
        assert!((r[0] + expected).abs() < 0.0001, "{id}");
    }
}
