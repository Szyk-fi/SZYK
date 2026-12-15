use rove_dsp::plaits::{
    modal::Modal,
    resonator::{stiffness, Resonator, MODE_COUNT},
    virtual_analog::Parameters,
};

#[test]
fn stiffness_endpoints_and_harmonic_modes() {
    assert_eq!(stiffness(0.0), Some(-0.0625));
    assert_eq!(stiffness(0.25), Some(0.0));
    assert_eq!(stiffness(1.0), Some(2.0));
    assert_eq!(stiffness(f32::NAN), None);
    let modes = Resonator::default()
        .modes(0.005, 0.25, 0.7, 0.5)
        .expect("modes");
    assert_eq!(modes.len(), MODE_COUNT);
    for (i, mode) in modes.iter().enumerate() {
        assert!((mode.frequency - 0.005 * (i + 1) as f32).abs() < 0.000001);
        assert!(mode.q >= 1.0 && mode.gain >= 0.0);
    }
}

#[test]
fn strike_tail_and_deterministic_continuous_excitation() {
    let mut a = Modal::new(48_000).expect("engine");
    let mut b = a;
    let p = Parameters {
        note: 60.0,
        harmonics: 0.25,
        timbre: 0.7,
        morph: 0.5,
    };
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    let mut energy = 0.0;
    for i in 0..256 {
        a.render_triggered(p, false, i == 0, 0.8, &mut l, &mut r)
            .expect("strike");
        b.render_triggered(p, false, i == 0, 0.8, &mut x, &mut y)
            .expect("copy");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        energy += l.iter().map(|s| s * s).sum::<f32>();
    }
    assert!(energy > 0.0 && energy.is_finite());
    for _ in 0..256 {
        a.render(p, &mut l, &mut r).expect("continuous");
        b.render(p, &mut x, &mut y).expect("copy");
        assert_eq!((l, r), (x, y));
    }
    assert!(l.iter().any(|v| v.abs() > 0.000001));
    assert!(a
        .render_triggered(p, false, true, f32::NAN, &mut l, &mut r)
        .is_none());
}
