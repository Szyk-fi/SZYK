use rove_dsp::{
    modal::{ModalBank, ModalPlan, Mode},
    physical_excitation::{bow_force, Continuous, PhysicalExciter, Strike},
};

#[test]
fn mallet_has_exact_contact_duration_and_endpoints() {
    let mut exciter = PhysicalExciter::new(42);
    let control = Continuous::new(0.0, 0.5, 0.0, 0.0).expect("control");
    exciter.trigger(Strike::new(5, 1.0, 0.0).expect("strike"));
    for expected in [0.0, 0.75, 1.0, 0.75, 0.0] {
        assert!(exciter.striking());
        let sample = exciter.tick(control, 0.0);
        assert_eq!(sample.contact, expected);
        assert_eq!(sample.breath, 0.0);
        assert_eq!(sample.bow, 0.0);
    }
    assert!(!exciter.striking());
    assert_eq!(exciter.tick(control, 0.0).contact, 0.0);
}

#[test]
fn breath_stream_is_independent_of_contact_trigger() {
    let control = Continuous::new(0.7, 0.4, 0.0, 0.0).expect("control");
    let mut a = PhysicalExciter::new(42);
    let mut b = PhysicalExciter::new(42);
    a.trigger(Strike::new(64, 0.8, 1.0).expect("strike"));
    let mut nonzero_contact = false;
    for _ in 0..256 {
        let x = a.tick(control, 0.0);
        let y = b.tick(control, 0.0);
        assert_eq!(x.breath, y.breath);
        assert!(x.contact.abs() <= 0.8);
        nonzero_contact |= x.contact != 0.0;
    }
    assert!(nonzero_contact);
    assert!(!a.striking());
    a.reset(42);
    b.reset(42);
    assert_eq!(a.tick(control, 0.0), b.tick(control, 0.0));
}

#[test]
fn friction_is_bounded_odd_and_pressure_dependent() {
    assert_eq!(bow_force(0.25, 1.0), Some(1.0));
    assert_eq!(bow_force(-0.25, 0.5), Some(-0.5));
    assert_eq!(bow_force(0.25, 0.0), Some(0.0));
    assert!(bow_force(1.0, 1.0).expect("force") < 1.0);
    for i in 0..=1024 {
        let velocity = i as f32 / 512.0;
        let a = bow_force(velocity, 1.0).expect("force");
        let b = bow_force(-velocity, 1.0).expect("force");
        assert!((0.0..=1.000001).contains(&a));
        assert_eq!(a, -b);
    }
    assert!(bow_force(f32::NAN, 1.0).is_none());
    assert!(Strike::new(0, 1.0, 0.0).is_none());
    assert!(Continuous::new(0.0, 0.0, 2.0, 0.0).is_none());
}

#[test]
fn contact_excites_existing_modal_bank() {
    let mode = Mode::new(0.03125, 30.0, 0.5).expect("mode");
    let plan = ModalPlan::new(&[mode]).expect("plan");
    let mut resonator = ModalBank::new(plan);
    let mut exciter = PhysicalExciter::new(7);
    let control = Continuous::new(0.0, 0.5, 0.0, 0.0).expect("control");
    exciter.trigger(Strike::new(9, 0.5, 0.0).expect("strike"));
    let mut peak = 0.0_f32;
    for i in 0..8192 {
        let source = exciter.tick(control, 0.0);
        let (main, aux) = resonator.tick(source.contact);
        assert!(main.is_finite());
        assert_eq!(aux, 0.0);
        peak = peak.max(main.abs());
        if i > 4096 {
            assert!(main.abs() < 0.0001);
        }
    }
    assert!(peak > 0.01);
}
