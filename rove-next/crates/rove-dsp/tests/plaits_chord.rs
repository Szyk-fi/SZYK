use rove_dsp::plaits::{
    chord::Chord,
    chord_bank::{inversion, CHORDS},
    divide_down::DivideDown,
    virtual_analog::Parameters,
};

#[test]
fn inversion_preserves_total_gain_and_root_mask() {
    for chord in 0..CHORDS.len() {
        for step in 0..=200 {
            let v = inversion(chord, step as f32 / 200.0).expect("voicing");
            assert!((v.amplitudes.iter().sum::<f32>() - 1.0).abs() < 1e-6);
            assert!(v.ratios.iter().all(|r| r.is_finite() && *r > 0.0));
            assert_ne!(v.root_mask, 0);
        }
    }
    assert!(inversion(11, 0.5).is_none());
    assert!(inversion(0, f32::NAN).is_none());
}

#[test]
fn divide_down_and_chord_render() {
    let mut organ = DivideDown::default();
    let mut l = [0.0; 128];
    organ
        .render(0.01, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], 0.5, &mut l)
        .expect("organ");
    assert!(l.iter().any(|s| s.abs() > 0.001));
    let mut a = Chord::new(48_000).expect("chord");
    let mut b = a;
    let (mut l, mut r) = ([0.0; 12], [0.0; 12]);
    let (mut x, mut y) = (l, r);
    let mut p = Parameters {
        note: 60.0,
        harmonics: 0.9,
        timbre: 0.4,
        morph: 0.0,
    };
    for i in 0..256 {
        p.morph = if i < 128 { 0.0 } else { 1.0 };
        a.render(p, &mut l, &mut r).expect("render");
        b.render(p, &mut x, &mut y).expect("render");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    assert!(l.iter().any(|s| s.abs() > 0.001));
    assert!(r.iter().any(|s| s.abs() > 0.001));
}
