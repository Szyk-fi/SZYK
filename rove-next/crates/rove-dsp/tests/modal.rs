use rove_dsp::{
    excitation::Exciter,
    modal::{ModalBank, ModalPlan, Mode, MAX_MODES},
};

#[test]
fn first_impulse_sample_matches_scalar_equation() {
    let mode = Mode::new(0.125, 10.0, 0.25).expect("mode");
    let mut bank = ModalBank::new(ModalPlan::new(&[mode]).expect("plan"));
    let pi = core::f64::consts::PI;
    let f = 0.125_f64;
    let g = f * (pi + f * f * (0.326 * pi.powi(3) + 0.1823 * pi.powi(5) * f * f));
    let expected = (0.25 * g / (1.0 + 0.1 * g + g * g)) as f32;
    let (main, aux) = bank.tick(1.0);
    assert!((main - expected).abs() < 0.000001);
    assert_eq!(aux, 0.0);
}

#[test]
fn split_outputs_and_state_isolation() {
    let mode = Mode::new(0.03125, 30.0, 0.5).expect("mode");
    let plan = ModalPlan::new(&[mode, mode]).expect("plan");
    let mut a = ModalBank::new(plan);
    let mut b = ModalBank::new(plan);
    let mut peak = 0.0_f32;
    for i in 0..8192 {
        let (main, aux) = a.tick(if i == 0 { 1.0 } else { 0.0 });
        assert_eq!(main, aux);
        assert!(main.is_finite());
        peak = peak.max(main.abs());
        assert_eq!(b.tick(0.0), (0.0, 0.0));
        if i > 4096 {
            assert!(main.abs() < 0.0001);
        }
    }
    assert!(peak > 0.01);
    a.reset();
    assert_eq!(a.tick(0.0), (0.0, 0.0));
}

#[test]
fn layout_stretch_damping_and_capacity() {
    let harmonic = ModalPlan::stretched(0.125, 0.0, 100.0, 0.0, &[1.0; 8])
        .expect("harmonic");
    assert_eq!(harmonic.len(), 3);
    assert_eq!(harmonic.mode(1).expect("second").frequency(), 0.25);
    assert!(harmonic.mode(1).expect("second").q() < harmonic.mode(0).expect("first").q());
    let stretched = ModalPlan::stretched(0.01, 0.1, 100.0, 1.0, &[1.0; 8])
        .expect("stretched");
    assert!(stretched.mode(1).expect("second").frequency() > 0.02);
    let mode = Mode::new(0.01, 2.0, 1.0).expect("mode");
    assert!(ModalPlan::new(&[mode; MAX_MODES + 1]).is_none());
    assert_eq!(
        ModalPlan::new(&[mode; MAX_MODES]).expect("full").len(),
        MAX_MODES
    );
    assert!(Mode::new(0.5, 1.0, 1.0).is_none());
    assert!(Mode::new(0.1, f32::NAN, 1.0).is_none());
    assert!(ModalPlan::stretched(0.01, 0.0, 1.0, 0.5, &[f32::NAN]).is_none());
}

#[test]
fn plan_exchange_keeps_survivors_and_clears_removed_modes() {
    let mode = Mode::new(0.05, 100.0, 0.25).expect("mode");
    let pair = ModalPlan::new(&[mode, mode]).expect("pair");
    let single = ModalPlan::new(&[mode]).expect("single");
    let mut bank = ModalBank::new(pair);
    let mut reference = ModalBank::new(single);
    bank.tick(1.0);
    reference.tick(1.0);
    bank.set_plan(single);
    assert_eq!(bank.tick(0.0), reference.tick(0.0));
    bank.set_plan(pair);
    assert_eq!(bank.tick(0.0), reference.tick(0.0));
}

#[test]
fn excitation_is_deterministic_and_invalid_controls_are_atomic() {
    let mut a = Exciter::new(42);
    let mut b = Exciter::new(42);
    assert!(a.strike(0.75));
    assert!(b.strike(0.75));
    assert!(!a.strike(f32::NAN));
    assert_eq!(a.tick(f32::NAN), None);
    assert_eq!(a.tick(0.0), Some(0.75));
    assert_eq!(b.tick(0.0), Some(0.75));
    assert_eq!(a.tick(0.0), Some(0.0));
    for _ in 0..256 {
        let sample = a.tick(0.5).expect("noise");
        assert!(sample.abs() <= 0.5);
        assert_eq!(Some(sample), b.tick(0.5));
    }
}
