use rove_dsp::plaits::{
    fm::{ratio_semitones, Fm},
    phase_distortion::PhaseDistortion,
    virtual_analog::Parameters,
};

#[test]
fn original_ratio_endpoints_and_unison() {
    assert_eq!(ratio_semitones(0.0), Some(-12.0));
    assert_eq!(ratio_semitones(30.0 / 128.0), Some(0.0));
    assert_eq!(ratio_semitones(1.0), Some(36.0));
    assert_eq!(ratio_semitones(f32::NAN), None);
}

#[test]
fn two_engine_families_render_both_outputs_and_reject_invalid_controls() {
    let mut fm = Fm::new(48_000).expect("FM");
    let mut pd = PhaseDistortion::new(48_000).expect("PD");
    let mut fm_copy = fm;
    let mut pd_copy = pd;
    let mut p = Parameters {
        note: 60.0,
        harmonics: 0.6,
        timbre: 0.8,
        morph: 0.2,
    };
    let (mut l, mut r) = ([0.0; 24], [0.0; 24]);
    let (mut x, mut y) = ([0.0; 24], [0.0; 24]);
    for step in 0..128 {
        p.morph = if step % 2 == 0 { 0.1 } else { 0.9 };
        fm.render(p, &mut l, &mut r).expect("FM");
        fm_copy.render(p, &mut x, &mut y).expect("FM");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        pd.render(p, &mut l, &mut r).expect("PD");
        pd_copy.render(p, &mut x, &mut y).expect("PD");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    assert!(l.iter().any(|s| s.abs() > 0.01));
    assert!(r.iter().any(|s| s.abs() > 0.01));
    p.note = f32::NAN;
    assert_eq!(fm.render(p, &mut l, &mut r), None);
    assert_eq!(pd.render(p, &mut l, &mut r), None);
    assert_eq!((l, r), (x, y));
}
