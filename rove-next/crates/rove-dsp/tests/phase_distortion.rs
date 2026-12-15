use rove_dsp::{
    msfa::sine::Sine,
    phase_distortion::{distort, PhaseControl, PhaseOscillator},
};

#[test]
fn phase_map_is_monotonic_and_continuous() {
    for breakpoint in [0.05, 0.2, 0.5, 0.8, 0.95] {
        assert_eq!(distort(0.0, breakpoint), Some(0.0));
        assert_eq!(distort(breakpoint, breakpoint), Some(0.5));
        assert_eq!(distort(1.0, breakpoint), Some(1.0));
        let mut last = 0.0;
        for i in 0..=1024 {
            let value = distort(f64::from(i) / 1024.0, breakpoint).expect("phase");
            assert!(value >= last && value <= 1.0);
            last = value;
        }
    }
    assert!(distort(f64::NAN, 0.5).is_none());
    assert!(distort(0.5, 0.0).is_none());
}

#[test]
fn quadrature_matches_reference() {
    let sine = Sine::new();
    let mut osc = PhaseOscillator::default();
    let control = PhaseControl::new(0.125, 0.5, -0.25).expect("control");
    for i in 0..16 {
        let angle = core::f64::consts::TAU * (f64::from(i) / 8.0 - 0.25);
        let (a, b) = osc.tick(&sine, control);
        assert!((f64::from(a) - angle.sin()).abs() < 0.00001);
        assert!((f64::from(b) - angle.cos()).abs() < 0.00001);
    }
    assert_eq!(osc.phase(), 0.0);
    assert!(!osc.reset(f64::NAN));
    assert_eq!(osc.phase(), 0.0);
    assert!(PhaseControl::new(0.5, 0.5, 0.0).is_none());
    assert!(PhaseControl::new(0.1, 0.5, f64::INFINITY).is_none());
}

#[test]
fn phase_state_is_partition_invariant() {
    let sine = Sine::new();
    let control = PhaseControl::new(0.03125, 0.2, 0.125).expect("control");
    let mut a = PhaseOscillator::default();
    let mut b = PhaseOscillator::default();
    let expected: Vec<_> = (0..4096).map(|_| a.tick(&sine, control)).collect();
    let mut actual = Vec::new();
    for start in (0..4096).step_by(37) {
        actual.extend((start..(start + 37).min(4096)).map(|_| b.tick(&sine, control)));
    }
    assert_eq!(expected, actual);
}
