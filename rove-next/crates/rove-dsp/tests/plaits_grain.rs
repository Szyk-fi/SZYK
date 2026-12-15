use rove_dsp::plaits::{grain::Grain, virtual_analog::Parameters};

#[test]
fn grain_outputs_are_finite_independent_and_distinct() {
    let mut a = Grain::new(48_000).expect("engine");
    let mut b = a;
    let mut p = Parameters {
        note: 60.0,
        harmonics: 0.3,
        timbre: 0.65,
        morph: 0.7,
    };
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    for i in 0..256 {
        p.morph = (i % 17) as f32 / 16.0;
        a.render(p, &mut l, &mut r).expect("render");
        b.render(p, &mut x, &mut y).expect("render");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    assert!(l.iter().any(|s| s.abs() > 0.0001));
    assert!(r.iter().any(|s| s.abs() > 0.0001));
    assert_ne!(l, r);
    p.timbre = f32::NAN;
    assert_eq!(a.render(p, &mut l, &mut r), None);
    assert_eq!((l, r), (x, y));
}
