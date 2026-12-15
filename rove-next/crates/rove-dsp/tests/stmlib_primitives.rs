use rove_dsp::stmlib::{filter, units, util};

#[test]
fn pitch_octaves_and_invalid_domain() {
    assert_eq!(units::semitones_to_ratio(0.0), Some(1.0));
    assert_eq!(units::semitones_to_ratio(12.0), Some(2.0));
    assert_eq!(units::semitones_to_ratio(-12.0), Some(0.5));
    assert_eq!(units::semitones_to_ratio_safe(240.0), Some(1_048_576.0));
    assert_eq!(units::semitones_to_ratio(128.0), None);
    assert_eq!(units::semitones_to_ratio(f32::NAN), None);
}

#[test]
fn utility_boundaries_and_state_rejection() {
    assert_eq!(util::interpolate(&[0.0, 2.0], 0.25), Some(0.5));
    assert_eq!(util::interpolate(&[0.0, 2.0], 1.0), None);
    assert_eq!(util::smooth_step(0.5), Some(0.5));
    assert_eq!(util::soft_clip(4.0), Some(1.0));
    assert_eq!(util::soft_clip(-4.0), Some(-1.0));
    assert_eq!(util::soft_convert(6.0), Some(i16::MAX));
    let mut s = util::Smoother::default();
    assert_eq!(s.one_pole(1.0, 0.5), Some(0.5));
    assert_eq!(s.slope(0.0, 0.5, 0.25), Some(0.375));
    assert_eq!(s.slew(1.0, 0.125), Some(0.5));
    assert_eq!(s.slew(f32::NAN, 1.0), None);
    assert_eq!(s.value(), 0.5);
}

#[test]
fn filter_impulse_and_rejected_input() {
    let mut dc = filter::DcBlocker::new(0.5).expect("pole");
    assert_eq!(dc.tick(1.0), Some(1.0));
    assert_eq!(dc.tick(0.0), Some(-0.5));
    assert_eq!(dc.tick(f32::NAN), None);
    assert_eq!(dc.tick(0.0), Some(-0.25));
    let mut one = filter::OnePole::new(1.0).expect("coefficient");
    assert_eq!(one.tick(1.0), Some((0.5, 0.5)));
    assert_eq!(one.tick(0.0), Some((0.5, -0.5)));
    let mut svf = filter::Svf::new(0.5, 2.0).expect("coefficients");
    let a = svf.tick(1.0).expect("impulse");
    assert!((a.high - 2.0 / 3.0).abs() < 1e-6);
    assert!((a.band - 1.0 / 3.0).abs() < 1e-6);
    assert!((a.low - 1.0 / 6.0).abs() < 1e-6);
    let mut copy = svf;
    assert!(svf.tick(f32::NAN).is_none());
    assert_eq!(
        svf.tick(0.0).expect("next").low,
        copy.tick(0.0).expect("next").low
    );
}

#[test]
fn positive_square_root_without_platform_math() {
    use rove_dsp::stmlib::util::positive_sqrt;
    for x in [0.000001_f32, 0.25, 1.0, 2.0, 100.0] {
        let y = positive_sqrt(x).expect("root");
        assert!((y * y - x).abs() <= x * 0.00001);
    }
    assert_eq!(positive_sqrt(0.0), Some(0.0));
    assert_eq!(positive_sqrt(-1.0), None);
    assert_eq!(positive_sqrt(f32::NAN), None);
}
