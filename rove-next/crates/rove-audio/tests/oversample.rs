use rove_audio::oversample::{Factor, OversampledShaper, LATENCY_FRAMES};
use rove_dsp::nonlinear::{Shape, Shaper};

#[test]
fn impulse_latency_and_stereo_isolation() {
    let dry = Shaper::new(Shape::HardClip, 1.0, 0.0, 0.0).expect("shaper");
    for factor in [Factor::Two, Factor::Four] {
        let mut engine = OversampledShaper::new(factor);
        assert_eq!(engine.latency_frames(), LATENCY_FRAMES);
        let mut peak = 0.0_f32;
        let mut peak_frame = 0;
        let mut sum = 0.0_f64;
        for i in 0..129 {
            let input = if i == 0 { [0.25, 0.0] } else { [0.0; 2] };
            let [l, r] = engine.tick(input, &dry);
            assert_eq!(r, 0.0);
            sum += f64::from(l);
            if l.abs() > peak {
                peak = l.abs();
                peak_frame = i;
            }
        }
        assert_eq!(peak_frame, LATENCY_FRAMES);
        assert!((sum - 0.25).abs() < 0.00001);
        engine.reset();
        assert_eq!(engine.tick([0.0; 2], &dry), [0.0; 2]);
    }
}

#[test]
fn steady_dc_and_partition_invariance() {
    let dry = Shaper::new(Shape::HardClip, 1.0, 0.0, 0.0).expect("shaper");
    let mut a = OversampledShaper::new(Factor::Four);
    let mut b = OversampledShaper::new(Factor::Four);
    let expected: Vec<_> = (0..512).map(|_| a.tick([0.25, -0.5], &dry)).collect();
    let mut actual = Vec::new();
    for start in (0..512).step_by(37) {
        actual.extend((start..(start + 37).min(512)).map(|_| b.tick([0.25, -0.5], &dry)));
    }
    assert_eq!(actual, expected);
    let [l, r] = actual[511];
    assert!((l - 0.25).abs() < 0.00001);
    assert!((r + 0.5).abs() < 0.00001);
}

fn amplitude(samples: &[f32], hz: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &sample) in samples.iter().enumerate() {
        let phase = core::f64::consts::TAU * hz * i as f64 / 48000.0;
        re += f64::from(sample) * phase.cos();
        im += f64::from(sample) * phase.sin();
    }
    2.0 * re.hypot(im) / samples.len() as f64
}

#[test]
fn selected_clipping_alias_is_reduced() {
    let clip = Shaper::new(Shape::HardClip, 3.0, 0.0, 1.0).expect("shaper");
    let input: Vec<_> = (0..5056)
        .map(|i| (0.8 * (core::f64::consts::TAU * 7000.0 * f64::from(i) / 48000.0).sin()) as f32)
        .collect();
    let base: Vec<_> = input.iter().map(|&x| clip.tick(x)).collect();
    let alias = amplitude(&base[256..], 13000.0);
    assert!(alias > 0.08);
    for factor in [Factor::Two, Factor::Four] {
        let mut engine = OversampledShaper::new(factor);
        let processed: Vec<_> = input
            .iter()
            .map(|&x| engine.tick([x, 0.0], &clip)[0])
            .collect();
        let reduced = amplitude(&processed[256..], 13000.0);
        assert!(reduced < alias * 0.05);
    }
}
