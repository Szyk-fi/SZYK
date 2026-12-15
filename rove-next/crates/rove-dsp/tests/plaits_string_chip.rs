use rove_dsp::plaits::{
    arpeggiator::{Arpeggiator, Mode},
    chiptune::{Chiptune, Trigger},
    ensemble::Ensemble,
    string_machine::StringMachine,
    virtual_analog::Parameters,
};

#[test]
fn arpeggiator_patterns_and_random_are_bounded() {
    let mut a = Arpeggiator::default();
    assert_eq!(a.clock(3, 1, Mode::Up), Some((1, 0)));
    assert_eq!(a.clock(3, 1, Mode::Up), Some((2, 0)));
    assert_eq!(a.clock(3, 1, Mode::UpDown), Some((1, 0)));
    assert_eq!(a.clock(3, 1, Mode::Down), Some((0, 0)));
    assert_eq!(a.clock(1, 1, Mode::Random), Some((0, 0)));
    assert_eq!(a.clock(0, 1, Mode::Up), None);
    let mut b = a;
    for _ in 0..100 {
        let x = a.clock(4, 4, Mode::Random).expect("step");
        assert!(x.0 < 4 && x.1 < 4);
        assert_eq!(b.clock(4, 4, Mode::Random), Some(x));
    }
}

#[test]
fn ensemble_dry_and_delayed_impulse() {
    let mut e = Ensemble::new(48_000).expect("ensemble");
    assert_eq!(e.tick(1.0, 0.0, 0.0, 0.0), Some((1.0, 0.0)));
    for _ in 0..191 {
        assert_eq!(e.tick(0.0, 0.0, 1.0, 0.0), Some((0.0, 0.0)));
    }
    let (l, r) = e.tick(0.0, 0.0, 1.0, 0.0).expect("tap");
    assert!((l - 0.66).abs() < 1e-6);
    assert!((r - 0.33).abs() < 1e-6);
}

#[test]
fn engines_render_two_finite_outputs() {
    let mut strings = StringMachine::new(48_000).expect("strings");
    let mut copy = strings.clone();
    let mut chip = Chiptune::new(48_000).expect("chip");
    let mut p = Parameters {
        note: 60.0,
        harmonics: 0.8,
        timbre: 0.4,
        morph: 0.6,
    };
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    for _ in 0..128 {
        strings.render(p, &mut l, &mut r).expect("strings");
        copy.render(p, &mut x, &mut y).expect("strings");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    assert!(l.iter().any(|s| s.abs() > 0.001));
    assert!(r.iter().any(|s| s.abs() > 0.001));
    for _ in 0..128 {
        chip.render(p, &mut l, &mut r).expect("chip");
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    assert!(l.iter().any(|s| s.abs() > 0.001));
    assert!(r.iter().any(|s| s.abs() > 0.001));
    assert!(chip.set_envelope(Some(0.4)));
    for i in 0..128 {
        let trigger = if i % 16 == 0 {
            Trigger::Rising
        } else {
            Trigger::Hold
        };
        chip.render_triggered(p, trigger, &mut l, &mut r)
            .expect("clocked chip");
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    p.harmonics = f32::NAN;
    assert_eq!(strings.render(p, &mut l, &mut r), None);
    assert_eq!(chip.render(p, &mut l, &mut r), None);
}
