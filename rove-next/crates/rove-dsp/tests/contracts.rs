use rove_dsp::{finite_sample, Delay, Ramp};

#[test]
fn feedback_delay_is_exactly_one_sample() {
    let mut delay = Delay::default();
    for (input, expected) in [
        (1.0_f32, 0.0_f32),
        (0.5, 1.0),
        (0.25, 0.5),
        (0.125, 0.25),
        (0.0, 0.125),
    ] {
        assert!((delay.tick(input) - expected).abs() < 1e-7);
    }
    delay.reset();
    assert!(delay.tick(0.0).abs() < 1e-7);
}

#[test]
fn ramp_is_block_independent_and_reaches_target() {
    fn render(block: usize) -> Vec<f32> {
        let mut ramp = Ramp::new(0.0);
        assert!(ramp.set(1.0, 128));
        let mut result = Vec::new();
        for group in (0..256).step_by(block) {
            for _ in group..(group + block).min(256) {
                result.push(ramp.tick());
            }
        }
        result
    }
    let reference = render(1);
    for block in [16, 32, 64, 128, 256, 512] {
        assert_eq!(render(block), reference);
    }
    assert!((reference[127] - 1.0).abs() < 1e-7);
}

#[test]
fn invalid_and_subnormal_samples_are_sanitized() {
    for value in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::from_bits(1),
    ] {
        assert!(finite_sample(value).abs() < f32::MIN_POSITIVE);
    }
    let mut ramp = Ramp::new(1.0);
    assert!(!ramp.set(f32::NAN, 4));
    assert!((ramp.tick() - 1.0).abs() < 1e-7);
    assert!(ramp.set(-f32::MAX, 2));
    assert!(ramp.tick().is_finite());
}
