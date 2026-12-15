use rove_dsp::plaits::{
    additive::Additive, virtual_analog::Parameters, waveshaping::Waveshaping,
};

#[test]
fn dual_outputs_and_independent_state() {
    let mut add = Additive::new(48_000).expect("additive");
    let mut wave = Waveshaping::new(48_000).expect("waveshaping");
    let mut copy_add = add;
    let mut copy_wave = wave;
    let (mut l, mut r) = ([0.0; 24], [0.0; 24]);
    let (mut x, mut y) = ([0.0; 24], [0.0; 24]);
    for i in 0..128 {
        let p = Parameters {
            note: 60.0,
            harmonics: (i % 17) as f32 / 16.0,
            timbre: 0.5,
            morph: 0.4,
        };
        add.render(p, &mut l, &mut r).expect("render");
        copy_add.render(p, &mut x, &mut y).expect("render");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
        wave.render(p, &mut l, &mut r).expect("render");
        copy_wave.render(p, &mut x, &mut y).expect("render");
        assert_eq!((l, r), (x, y));
        assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    }
    let p = Parameters {
        note: 60.0,
        harmonics: f32::NAN,
        timbre: 0.5,
        morph: 0.4,
    };
    assert_eq!(add.render(p, &mut l, &mut r), None);
    assert_eq!(wave.render(p, &mut l, &mut r), None);
    assert_eq!((l, r), (x, y));
}

#[test]
fn additive_produces_audible_integer_and_organ_outputs() {
    let mut engine = Additive::new(48_000).expect("engine");
    let p = Parameters {
        note: 48.0,
        harmonics: 0.0,
        timbre: 0.0,
        morph: 0.9,
    };
    let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
    for _ in 0..16 {
        engine.render(p, &mut l, &mut r).expect("render");
    }
    assert!(l.iter().any(|s| s.abs() > 0.001));
    assert!(r.iter().any(|s| s.abs() > 0.001));
}
