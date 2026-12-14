use rove_dsp::stmlib::{
    blep, integrated_blep, Gate, HysteresisFilter, Interpolator, Quantizer, Random,
};

#[test]
fn original_lcg_vectors_and_independent_instances() {
    let expected = [
        0x3fb5_1b0c,
        0x4594_1afb,
        0x6a37_541e,
        0xe3b0_2ce5,
        0x60a1_7900,
        0x4bd8_185f,
    ];
    let mut a = Random::default();
    let mut b = Random::default();
    let mut samples = Random::default();
    for word in expected {
        assert_eq!(a.word(), word);
        assert_eq!(a.state(), word);
        assert_eq!(samples.sample(), (word >> 16) as i16);
    }
    for word in expected {
        assert_eq!(b.word(), word);
    }
    let mut a = Random::new(0);
    let mut b = Random::new(0);
    for _ in 0..1024 {
        assert_eq!(a.unit(), b.word() as f32 / 4_294_967_296.0);
    }
}

#[test]
fn gates_keep_firmware_bit_encoding() {
    let mut gate = Gate::default();
    for (input, expected) in [
        (false, 0),
        (true, 3),
        (true, 1),
        (false, 4),
        (false, 0),
        (true, 3),
        (false, 4),
    ] {
        assert_eq!(gate.tick(input) as u8, expected);
    }
}

#[test]
fn hysteresis_prevents_boundary_chatter_in_both_quantizer_modes() {
    let mut q = Quantizer::new(5, 0.25, true).expect("quantizer");
    for (input, expected) in [(0.2, 1), (0.125, 1), (0.05, 0), (1.0, 4)] {
        assert_eq!(q.process(0, input), Some(expected));
    }
    assert_eq!(q.process(0, f32::NAN), None);
    assert_eq!(q.value(), 4);
    q.reset();
    assert_eq!(q.process(2, 0.0), Some(2));
    let mut q = Quantizer::new(8, 0.25, false).expect("quantizer");
    for (input, expected) in [(0.16, 1), (0.125, 1), (0.09, 0), (1.0, 7)] {
        assert_eq!(q.process(0, input), Some(expected));
    }
    assert_eq!(q.process(i32::MIN, 0.0), Some(0));
    assert_eq!(q.process(i32::MAX, 1.0), Some(7));
    assert!(Quantizer::new(0, 0.25, true).is_none());
    assert!(Quantizer::new(8, f32::NAN, true).is_none());
    let mut single = Quantizer::new(1, 0.0, true).expect("single");
    assert_eq!(single.process(0, 1.0), Some(0));
}

#[test]
fn deadband_filter_matches_original_piecewise_equation() {
    let mut filter = HysteresisFilter::new(0.125).expect("filter");
    for (input, expected) in [
        (0.0625, 0.0),
        (0.5, 0.375),
        (0.4375, 0.375),
        (0.0, 0.125),
        (-0.5, -0.375),
    ] {
        assert_eq!(filter.process(input), Some(expected));
    }
    assert_eq!(filter.process(f32::INFINITY), None);
    assert_eq!(filter.value(), -0.375);
    let mut direct = HysteresisFilter::new(0.0).expect("filter");
    assert_eq!(direct.process(0.75), Some(0.75));
    assert!(HysteresisFilter::new(-1.0).is_none());
}

#[test]
fn polynomial_corrections_match_reference_values() {
    assert_eq!(blep(0.0), Some((0.0, -0.5)));
    assert_eq!(blep(0.5), Some((0.125, -0.125)));
    assert_eq!(blep(1.0), Some((0.5, 0.0)));
    assert_eq!(integrated_blep(0.0), Some((0.0, 0.1875)));
    assert_eq!(integrated_blep(0.5), Some((7.0 / 256.0, 7.0 / 256.0)));
    assert_eq!(integrated_blep(1.0), Some((0.1875, 0.0)));
    assert!(blep(f32::NAN).is_none());
    assert!(integrated_blep(1.1).is_none());
}

#[test]
fn interpolation_is_bounded_and_preserves_additive_state() {
    let mut i = Interpolator::new(0.0, 1.0, 4).expect("interpolator");
    assert_eq!(i.subsample(0.5), Some(0.125));
    for v in [0.25, 0.5, 0.75, 1.0] {
        assert_eq!(i.advance(), Some(v));
    }
    assert_eq!(i.advance(), None);
    assert_eq!(i.value(), 1.0);
    assert_eq!(i.subsample(0.5), None);
    assert!(Interpolator::new(0.0, 1.0, 0).is_none());
    assert!(Interpolator::new(-f32::MAX, f32::MAX, 1).is_none());
}
