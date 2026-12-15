use rove_audio::{
    fft::{Complex, FftPlan},
    stft::Stft,
};

#[test]
fn forward_matches_direct_dft_and_inverse_round_trips() {
    let n = 64;
    let plan = FftPlan::new(n).expect("plan");
    let input: Vec<_> = (0..n)
        .map(|i| Complex {
            re: (i as f64 * 0.37).sin(),
            im: (i as f64 * 0.21).cos(),
        })
        .collect();
    let mut work = input.clone();
    assert!(plan.forward(&mut work));
    for (k, actual) in work.iter().enumerate() {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, value) in input.iter().enumerate() {
            let phase = -core::f64::consts::TAU * (i * k) as f64 / n as f64;
            re += value.re * phase.cos() - value.im * phase.sin();
            im += value.re * phase.sin() + value.im * phase.cos();
        }
        assert!((actual.re - re).abs() < 1e-10);
        assert!((actual.im - im).abs() < 1e-10);
    }
    assert!(plan.inverse(&mut work));
    for (actual, expected) in work.iter().zip(input) {
        assert!((actual.re - expected.re).abs() < 1e-12);
        assert!((actual.im - expected.im).abs() < 1e-12);
    }
}

#[test]
fn overlap_add_reconstructs_unmodified_signal() {
    let size = 128;
    let hop = 32;
    let mut stft = Stft::new(size, hop).expect("stft");
    let input: Vec<_> = (0..1024).map(|i| (i as f32 * 0.137).sin()).collect();
    let mut out = [0.0; 32];
    for start in (0..=input.len() - size).step_by(hop) {
        stft.analyze(&input[start..start + size]).expect("analysis");
        assert!(stft.synthesize(&mut out));
        for (i, &actual) in out.iter().enumerate() {
            let expected = if start + i == 0 {
                0.0
            } else {
                input[start + i]
            };
            assert!((actual - expected).abs() < 0.00001);
        }
    }
}

#[test]
fn zeroed_bins_produce_silence_and_frame_is_consumed_once() {
    let mut stft = Stft::new(64, 32).expect("stft");
    let mut output = [0.0; 32];
    assert!(!stft.synthesize(&mut output));
    stft.analyze(&[1.0; 64])
        .expect("analysis")
        .fill(Complex::default());
    assert!(!stft.synthesize(&mut [0.0; 31]));
    assert!(stft.synthesize(&mut output));
    assert_eq!(output, [0.0; 32]);
    assert!(!stft.synthesize(&mut output));
    stft.reset();
    assert!(!stft.synthesize(&mut output));
}

#[test]
fn invalid_sizes_and_nonfinite_bins_are_rejected() {
    assert!(FftPlan::new(96).is_none());
    assert!(Stft::new(128, 0).is_none());
    assert!(Stft::new(128, 48).is_none());
    assert!(Stft::new(128, 128).is_none());
    let mut stft = Stft::new(64, 32).expect("stft");
    let bins = stft.analyze(&[0.0; 64]).expect("analysis");
    bins[0].re = f64::NAN;
    let mut output = [1.0; 32];
    assert!(!stft.synthesize(&mut output));
    assert_eq!(output, [1.0; 32]);
}
